#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0601
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <iphlpapi.h>
#include <sddl.h>
#include <tcpmib.h>
#include <udpmib.h>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cwctype>
#include <deque>
#include <fstream>
#include <iostream>
#include <mutex>
#include <memory>
#include <shared_mutex>
#include <sstream>
#include <string>
#include <thread>
#include <unordered_map>
#include <unordered_set>
#include <vector>

#include <timeapi.h>

#include "windivert.h"

#pragma comment(lib, "winmm.lib")

namespace {

constexpr wchar_t kPipeName[] = L"\\\\.\\pipe\\PulseNetworkControl";
// Large batches cut the number of kernel round trips per packet. The buffer
// holds roughly 650 full-size packets; WinDivert returns fewer when a batch
// would not fit, so oversized (LSO) packets still arrive intact.
constexpr std::size_t kReceiveBatchSize = WINDIVERT_BATCH_MAX;
constexpr std::size_t kReceiveBufferBytes = 1024u * 1024u;
// A single batched receive path preserves packet order for each TCP flow.
// Multiple synchronous readers can reinject a later batch before an earlier
// one, which looks like loss to TCP and sharply reduces high-speed downloads.
constexpr std::size_t kReceiveWorkerCount = 1u;
constexpr std::size_t kSchedulerBatchSize = 128u;
// Separate workers keep independent application token buckets from sharing a
// single reinjection ceiling. The sending guard below still serializes each
// individual shaper while allowing unrelated apps to send concurrently.
constexpr std::size_t kSchedulerWorkerCount = 4u;
constexpr std::size_t kMaxQueuedBytes = 128u * 1024u * 1024u;
constexpr std::size_t kMaxQueuedBytesPerShaper = 32u * 1024u * 1024u;
constexpr std::size_t kMaximumTransmissionUnit = 1500u;
// User-mode ingress shaping reacts much more strongly to loss than a router
// queue because the packet has already reached the host. Flow isolation does
// the immediate latency work; CoDel is deliberately conservative here and
// only acts on a queue that has remained persistently bloated.
constexpr std::uint64_t kDefaultCoDelTargetMs = 5;
constexpr std::uint64_t kDefaultCoDelIntervalMs = 5000;
constexpr std::uint64_t kDefaultDropSpacingMs = 2500;
constexpr std::uint64_t kDefaultPacingBurstMs = 5;
constexpr std::uint64_t kDefaultBufferWindowMs = 2000;

struct Policy {
    std::uint64_t uploadBps = 0;
    std::uint64_t downloadBps = 0;
};

// A limit on everything this PC sends and receives. It is a second stage after
// the per-application shapers: a managed app's packets pass its own cap first and
// then share this one with the rest of the traffic.
struct GlobalLimit {
    std::uint64_t uploadBps = 0;
    std::uint64_t downloadBps = 0;
    bool includeLan = true;

    bool Active() const { return uploadBps != 0 || downloadBps != 0; }
    std::uint64_t Rate(bool outbound) const { return outbound ? uploadBps : downloadBps; }
};

constexpr char kGlobalPolicyKey[] = "*";
constexpr char kGlobalUploadShaper[] = "*|up";
constexpr char kGlobalDownloadShaper[] = "*|down";

struct TrafficStat;

struct QueuedPacket {
    std::vector<std::uint8_t> bytes;
    WINDIVERT_ADDRESS address{};
    std::chrono::steady_clock::time_point enqueued;
    // Counted when the packet is actually delivered, so the reported rate is
    // what the application receives after shaping, not what reached the NIC.
    TrafficStat* traffic = nullptr;
    std::uint64_t flowKey = 0;
    // Set while the packet waits for its application's cap and still has to pass
    // the whole-PC limit afterwards.
    bool globalPending = false;
};

struct FlowQueue {
    std::deque<QueuedPacket> packets;
    std::size_t bytes = 0;
    std::chrono::steady_clock::time_point firstAboveTarget;
    std::chrono::steady_clock::time_point nextDrop;
    std::uint32_t dropCount = 0;
    bool dropping = false;
};

struct ShaperQueue {
    std::uint64_t rate = 0;
    std::uint64_t limitRate = 0;
    std::uint64_t limitWindowMs = 0;
    std::size_t queueLimit = kMaximumTransmissionUnit * 4u;
    std::size_t bytes = 0;
    std::chrono::steady_clock::time_point nextSend;
    std::chrono::steady_clock::time_point batchReady;
    std::chrono::steady_clock::time_point tokenUpdated;
    std::uint64_t tokens = 0;
    std::uint64_t tokenCapacity = 0;
    bool sending = false;
    bool global = false;
    std::unordered_map<std::uint64_t, FlowQueue> flows;
    std::deque<std::uint64_t> activeFlows;
};

struct TrafficStat {
    std::atomic<std::uint64_t> uploadBytes{0};
    std::atomic<std::uint64_t> downloadBytes{0};
    std::uint64_t previousUploadBytes = 0;
    std::uint64_t previousDownloadBytes = 0;
};

std::atomic<bool> gRunning{true};
HANDLE gFlowHandle = INVALID_HANDLE_VALUE;
HANDLE gNetworkHandle = INVALID_HANDLE_VALUE;
std::mutex gNetworkHandleMutex;
std::condition_variable gNetworkHandleReleased;
std::unordered_map<HANDLE, std::size_t> gNetworkHandleUsers;
std::mutex gCaptureRequestMutex;
std::condition_variable gCaptureRequestChanged;
std::atomic<std::uint64_t> gCaptureRequestGeneration{0};
std::atomic<std::uint64_t> gCaptureAppliedGeneration{0};
std::atomic<std::size_t> gCapturePortCount{0};
std::atomic<std::size_t> gCaptureFilterBytes{0};
std::atomic<std::uint64_t> gCaptureRebuildFailures{0};
std::atomic<bool> gCaptureActive{false};
std::atomic<bool> gCaptureFallback{false};
std::atomic<bool> gCaptureGlobal{false};
// Payload traffic delivered through the engine since it started.
std::atomic<std::uint64_t> gDeliveredUploadBytes{0};
std::atomic<std::uint64_t> gDeliveredDownloadBytes{0};
std::shared_mutex gPolicyMutex;
std::unordered_map<std::string, Policy> gPolicies;
GlobalLimit gGlobalLimit;
std::atomic<std::uint64_t> gPolicyGeneration{1};
std::shared_mutex gFlowMutex;
std::unordered_map<std::string, std::string> gFlowPaths;
std::atomic<std::uint64_t> gObservedFlows{0};
std::atomic<std::uint64_t> gPayloadPackets{0};
std::atomic<std::uint64_t> gMappedPackets{0};
std::atomic<std::uint64_t> gPolicyMatchedPackets{0};
std::atomic<std::uint64_t> gRouteCacheHits{0};
std::atomic<std::uint64_t> gRouteCacheMisses{0};
std::atomic<std::uint64_t> gDroppedPackets{0};
std::atomic<std::uint64_t> gCoalescedPackets{0};
std::atomic<std::uint64_t> gAqmDroppedPackets{0};
std::atomic<std::uint64_t> gSendFailures{0};
std::atomic<std::uint64_t> gReceiveBatches{0};
std::atomic<std::uint64_t> gReceivedPackets{0};
std::atomic<std::uint64_t> gSchedulerBatches{0};
std::atomic<std::uint64_t> gScheduledPackets{0};
std::atomic<std::uint64_t> gFastPathPackets{0};
std::atomic<std::uint64_t> gQueuedPolicyPackets{0};
std::atomic<std::uint64_t> gCoDelTargetMs{kDefaultCoDelTargetMs};
std::atomic<std::uint64_t> gCoDelIntervalMs{kDefaultCoDelIntervalMs};
std::atomic<std::uint64_t> gDropSpacingMs{kDefaultDropSpacingMs};
std::atomic<std::uint64_t> gPacingBurstMs{kDefaultPacingBurstMs};
std::atomic<std::uint64_t> gBufferWindowMs{kDefaultBufferWindowMs};
std::mutex gQueueMutex;
std::condition_variable gQueueChanged;
std::unordered_map<std::string, ShaperQueue> gShapers;
std::size_t gQueuedBytes = 0;
std::shared_mutex gTrafficMutex;
std::unordered_map<std::string, TrafficStat> gTraffic;
std::chrono::steady_clock::time_point gTrafficSampleTime;

std::string WideToUtf8(const std::wstring& input) {
    if (input.empty()) return {};
    const int required = WideCharToMultiByte(CP_UTF8, 0, input.data(),
        static_cast<int>(input.size()), nullptr, 0, nullptr, nullptr);
    if (required <= 0) return {};
    std::string output(static_cast<std::size_t>(required), '\0');
    WideCharToMultiByte(CP_UTF8, 0, input.data(), static_cast<int>(input.size()),
        output.data(), required, nullptr, nullptr);
    return output;
}

std::wstring Utf8ToWide(const std::string& input) {
    if (input.empty()) return {};
    const int required = MultiByteToWideChar(CP_UTF8, 0, input.data(),
        static_cast<int>(input.size()), nullptr, 0);
    if (required <= 0) return {};
    std::wstring output(static_cast<std::size_t>(required), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, input.data(), static_cast<int>(input.size()),
        output.data(), required);
    return output;
}

std::wstring LowerPath(std::wstring value) {
    std::transform(value.begin(), value.end(), value.begin(),
        [](wchar_t ch) { return static_cast<wchar_t>(std::towlower(ch)); });
    return value;
}

std::string ProcessPath(DWORD processId) {
    HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, processId);
    if (process == nullptr) return {};
    std::wstring path(32768, L'\0');
    DWORD length = static_cast<DWORD>(path.size());
    const BOOL success = QueryFullProcessImageNameW(process, 0, path.data(), &length);
    CloseHandle(process);
    if (!success || length == 0) return {};
    path.resize(length);
    return WideToUtf8(LowerPath(std::move(path)));
}

int HexValue(char ch) {
    if (ch >= '0' && ch <= '9') return ch - '0';
    if (ch >= 'a' && ch <= 'f') return ch - 'a' + 10;
    if (ch >= 'A' && ch <= 'F') return ch - 'A' + 10;
    return -1;
}

std::string DecodeHex(const std::string& encoded) {
    if ((encoded.size() & 1u) != 0) return {};
    std::string decoded;
    decoded.reserve(encoded.size() / 2);
    for (std::size_t index = 0; index < encoded.size(); index += 2) {
        const int high = HexValue(encoded[index]);
        const int low = HexValue(encoded[index + 1]);
        if (high < 0 || low < 0) return {};
        decoded.push_back(static_cast<char>((high << 4) | low));
    }
    return decoded;
}

std::string EncodeHex(const std::string& value) {
    constexpr char digits[] = "0123456789abcdef";
    std::string encoded;
    encoded.reserve(value.size() * 2u);
    for (const unsigned char byte : value) {
        encoded.push_back(digits[byte >> 4]);
        encoded.push_back(digits[byte & 0x0f]);
    }
    return encoded;
}

bool LoadPolicies(const std::wstring& filePath, std::string& error) {
    std::ifstream input(filePath, std::ios::binary);
    if (!input) {
        error = "Unable to open the Pulse network policy file.";
        return false;
    }
    std::unordered_map<std::string, Policy> updated;
    GlobalLimit globalLimit;
    std::string line;
    while (std::getline(input, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty()) continue;
        const std::size_t first = line.find('\t');
        const std::size_t second = first == std::string::npos ? first : line.find('\t', first + 1);
        if (first == std::string::npos || second == std::string::npos) continue;
        const std::string path = DecodeHex(line.substr(0, first));
        if (path.empty()) continue;
        try {
            Policy policy;
            policy.uploadBps = std::stoull(line.substr(first + 1, second - first - 1));
            policy.downloadBps = std::stoull(line.substr(second + 1));
            if (path == kGlobalPolicyKey) {
                // <"*">  <upload>  <download>  <1 = local network counts too>
                globalLimit.uploadBps = policy.uploadBps;
                globalLimit.downloadBps = policy.downloadBps;
                const std::size_t third = line.find('\t', second + 1);
                globalLimit.includeLan = third == std::string::npos ||
                    line.compare(third + 1, std::string::npos, "0") != 0;
                continue;
            }
            if (policy.uploadBps != 0 || policy.downloadBps != 0) updated[path] = policy;
        } catch (...) {
            continue;
        }
    }
    {
        std::unique_lock<std::shared_mutex> lock(gPolicyMutex);
        gPolicies = std::move(updated);
        gGlobalLimit = globalLimit;
        gPolicyGeneration.fetch_add(1, std::memory_order_release);
    }
    {
        // Packets already waiting follow the new limit; a removed one lets them go.
        std::lock_guard<std::mutex> lock(gQueueMutex);
        for (const bool outbound : {true, false}) {
            const auto shaper = gShapers.find(outbound ?
                kGlobalUploadShaper : kGlobalDownloadShaper);
            if (shaper == gShapers.end()) continue;
            shaper->second.rate = globalLimit.Rate(outbound);
            shaper->second.nextSend = {};
        }
    }
    gQueueChanged.notify_all();
    return true;
}

std::string FormatAddress(const UINT32 address[4], bool ipv6) {
    char buffer[64]{};
    if (!WinDivertHelperFormatIPv6Address(address, buffer, sizeof(buffer))) return {};
    std::string result(buffer);
    if (!ipv6 && result.rfind("::ffff:", 0) == 0) result.erase(0, 7);
    return result;
}

std::string FlowKey(const WINDIVERT_ADDRESS& address) {
    const bool ipv6 = address.IPv6 != 0;
    return std::to_string(address.Flow.Protocol) + "|" +
        FormatAddress(address.Flow.LocalAddr, ipv6) + "|" +
        std::to_string(address.Flow.LocalPort) + "|" +
        FormatAddress(address.Flow.RemoteAddr, ipv6) + "|" +
        std::to_string(address.Flow.RemotePort);
}

std::string EndpointKey(UINT8 protocol, const std::string& localAddress,
    UINT16 localPort) {
    return std::to_string(protocol) + "|" + localAddress + "|" +
        std::to_string(localPort) + "|*|0";
}

void StoreFlow(const std::string& key, const std::string& endpoint,
    const std::string& processPath) {
    if (processPath.empty()) return;
    std::unique_lock<std::shared_mutex> lock(gFlowMutex);
    if (!key.empty()) gFlowPaths[key] = processPath;
    if (!endpoint.empty()) gFlowPaths[endpoint] = processPath;
}

TrafficStat* GetTrafficStat(const std::string& path) {
    {
        std::shared_lock<std::shared_mutex> lock(gTrafficMutex);
        const auto existing = gTraffic.find(path);
        if (existing != gTraffic.end()) return &existing->second;
    }
    std::unique_lock<std::shared_mutex> lock(gTrafficMutex);
    return &gTraffic.try_emplace(path).first->second;
}

std::string IPv4Text(DWORD value) {
    IN_ADDR address{};
    address.S_un.S_addr = value;
    char text[INET_ADDRSTRLEN]{};
    return InetNtopA(AF_INET, &address, text, sizeof(text)) ? text : std::string{};
}

std::string IPv6Text(const UCHAR value[16]) {
    char text[INET6_ADDRSTRLEN]{};
    return InetNtopA(AF_INET6, value, text, sizeof(text)) ? text : std::string{};
}

void SeedExistingConnections() {
    DWORD size = 0;
    GetExtendedTcpTable(nullptr, &size, FALSE, AF_INET,
        TCP_TABLE_OWNER_PID_ALL, 0);
    std::vector<BYTE> tcp4Buffer(size);
    if (size != 0 && GetExtendedTcpTable(tcp4Buffer.data(), &size, FALSE, AF_INET,
            TCP_TABLE_OWNER_PID_ALL, 0) == NO_ERROR) {
        const auto* table = reinterpret_cast<const MIB_TCPTABLE_OWNER_PID*>(tcp4Buffer.data());
        for (DWORD index = 0; index < table->dwNumEntries; ++index) {
            const auto& row = table->table[index];
            const std::string local = IPv4Text(row.dwLocalAddr);
            const std::string remote = IPv4Text(row.dwRemoteAddr);
            const UINT16 localPort = ntohs(static_cast<UINT16>(row.dwLocalPort));
            const UINT16 remotePort = ntohs(static_cast<UINT16>(row.dwRemotePort));
            const std::string key = "6|" + local + "|" + std::to_string(localPort) +
                "|" + remote + "|" + std::to_string(remotePort);
            StoreFlow(key, std::string{}, ProcessPath(row.dwOwningPid));
        }
    }

    size = 0;
    GetExtendedTcpTable(nullptr, &size, FALSE, AF_INET6,
        TCP_TABLE_OWNER_PID_ALL, 0);
    std::vector<BYTE> tcp6Buffer(size);
    if (size != 0 && GetExtendedTcpTable(tcp6Buffer.data(), &size, FALSE, AF_INET6,
            TCP_TABLE_OWNER_PID_ALL, 0) == NO_ERROR) {
        const auto* table = reinterpret_cast<const MIB_TCP6TABLE_OWNER_PID*>(tcp6Buffer.data());
        for (DWORD index = 0; index < table->dwNumEntries; ++index) {
            const auto& row = table->table[index];
            const std::string local = IPv6Text(row.ucLocalAddr);
            const std::string remote = IPv6Text(row.ucRemoteAddr);
            const UINT16 localPort = ntohs(static_cast<UINT16>(row.dwLocalPort));
            const UINT16 remotePort = ntohs(static_cast<UINT16>(row.dwRemotePort));
            const std::string key = "6|" + local + "|" + std::to_string(localPort) +
                "|" + remote + "|" + std::to_string(remotePort);
            StoreFlow(key, std::string{}, ProcessPath(row.dwOwningPid));
        }
    }

    size = 0;
    GetExtendedUdpTable(nullptr, &size, FALSE, AF_INET,
        UDP_TABLE_OWNER_PID, 0);
    std::vector<BYTE> udp4Buffer(size);
    if (size != 0 && GetExtendedUdpTable(udp4Buffer.data(), &size, FALSE, AF_INET,
            UDP_TABLE_OWNER_PID, 0) == NO_ERROR) {
        const auto* table = reinterpret_cast<const MIB_UDPTABLE_OWNER_PID*>(udp4Buffer.data());
        for (DWORD index = 0; index < table->dwNumEntries; ++index) {
            const auto& row = table->table[index];
            StoreFlow({}, EndpointKey(IPPROTO_UDP, IPv4Text(row.dwLocalAddr),
                ntohs(static_cast<UINT16>(row.dwLocalPort))), ProcessPath(row.dwOwningPid));
        }
    }

    size = 0;
    GetExtendedUdpTable(nullptr, &size, FALSE, AF_INET6,
        UDP_TABLE_OWNER_PID, 0);
    std::vector<BYTE> udp6Buffer(size);
    if (size != 0 && GetExtendedUdpTable(udp6Buffer.data(), &size, FALSE, AF_INET6,
            UDP_TABLE_OWNER_PID, 0) == NO_ERROR) {
        const auto* table = reinterpret_cast<const MIB_UDP6TABLE_OWNER_PID*>(udp6Buffer.data());
        for (DWORD index = 0; index < table->dwNumEntries; ++index) {
            const auto& row = table->table[index];
            StoreFlow({}, EndpointKey(IPPROTO_UDP, IPv6Text(row.ucLocalAddr),
                ntohs(static_cast<UINT16>(row.dwLocalPort))), ProcessPath(row.dwOwningPid));
        }
    }
}

struct CaptureRoute {
    std::string path;
    std::string uploadShaperKey;
    std::string downloadShaperKey;
    Policy policy;
    TrafficStat* traffic = nullptr;
};

using CaptureRouteMap = std::unordered_map<std::uint32_t, CaptureRoute>;

struct CaptureState {
    CaptureRouteMap routes;
    GlobalLimit global;
};

struct CaptureFilter {
    std::string expression = "false";
    std::size_t portCount = 0;
    std::shared_ptr<const CaptureState> state =
        std::make_shared<const CaptureState>();
};

std::shared_ptr<const CaptureState> gCaptureState =
    std::make_shared<const CaptureState>();

std::uint32_t CaptureRouteKey(UINT8 protocol, UINT16 port) {
    return (static_cast<std::uint32_t>(protocol) << 16u) | port;
}

bool ParseFlowLocalPort(const std::string& key, UINT8& protocol, UINT16& port) {
    const std::size_t first = key.find('|');
    if (first == std::string::npos) return false;
    const std::size_t second = key.find('|', first + 1);
    if (second == std::string::npos) return false;
    const std::size_t third = key.find('|', second + 1);
    if (third == std::string::npos) return false;
    try {
        const unsigned long parsedProtocol = std::stoul(key.substr(0, first));
        const unsigned long parsedPort = std::stoul(
            key.substr(second + 1, third - second - 1));
        if ((parsedProtocol != IPPROTO_TCP && parsedProtocol != IPPROTO_UDP) ||
                parsedPort == 0 || parsedPort > 65535) return false;
        protocol = static_cast<UINT8>(parsedProtocol);
        port = static_cast<UINT16>(parsedPort);
        return true;
    } catch (...) {
        return false;
    }
}

std::string PortTests(const char* protocol, const char* field,
    const std::vector<UINT16>& ports) {
    std::string tests;
    for (const UINT16 port : ports) {
        if (!tests.empty()) tests += " or ";
        tests += std::string(protocol) + '.' + field + "==" +
            std::to_string(port);
    }
    return tests;
}

std::string PortFilterClause(const char* protocol,
    const std::vector<UINT16>& uploadPorts,
    const std::vector<UINT16>& downloadPorts) {
    std::string directions;
    if (!uploadPorts.empty()) {
        directions = "(outbound and (" +
            PortTests(protocol, "SrcPort", uploadPorts) + "))";
    }
    if (!downloadPorts.empty()) {
        if (!directions.empty()) directions += " or ";
        directions += "(inbound and (" +
            PortTests(protocol, "DstPort", downloadPorts) + "))";
    }
    return directions.empty() ? std::string{} :
        std::string(protocol) + " and (" + directions + ')';
}

// Local networks, link-local, multicast and broadcast: the addresses a whole-PC
// limit leaves alone when it covers internet traffic only. IsLocalRemote() applies
// the same ranges to captured packets.
std::string InternetAddressTest(const char* field) {
    const std::string v4 = std::string("ip.") + field;
    const std::string v6 = std::string("ipv6.") + field;
    return "(ip ? (" + v4 + " < 224.0.0.0"
        " and (" + v4 + " < 10.0.0.0 or " + v4 + " > 10.255.255.255)"
        " and (" + v4 + " < 127.0.0.0 or " + v4 + " > 127.255.255.255)"
        " and (" + v4 + " < 169.254.0.0 or " + v4 + " > 169.254.255.255)"
        " and (" + v4 + " < 172.16.0.0 or " + v4 + " > 172.31.255.255)"
        " and (" + v4 + " < 192.168.0.0 or " + v4 + " > 192.168.255.255))"
        " : " + v6 + " < fc00::)";
}

bool IsLocalRemote(const WINDIVERT_IPHDR* ip, const WINDIVERT_IPV6HDR* ipv6,
    bool outbound) {
    if (ip != nullptr) {
        const std::uint32_t remote = ntohl(outbound ? ip->DstAddr : ip->SrcAddr);
        return remote >= 0xE0000000u || (remote >> 24) == 10u ||
            (remote >> 24) == 127u || (remote >> 16) == 0xA9FEu ||
            (remote >> 20) == 0xAC1u || (remote >> 16) == 0xC0A8u;
    }
    if (ipv6 != nullptr) {
        const auto* remote = reinterpret_cast<const std::uint8_t*>(
            outbound ? ipv6->DstAddr : ipv6->SrcAddr);
        return remote[0] >= 0xFCu;
    }
    return true;
}

// Everything the whole-PC limit applies to. Without `includeLan` local traffic
// never leaves the kernel.
std::string GlobalFilterClause(const GlobalLimit& limit) {
    std::string directions;
    for (const bool outbound : {true, false}) {
        if (limit.Rate(outbound) == 0) continue;
        if (!directions.empty()) directions += " or ";
        directions += outbound ? "(outbound" : "(inbound";
        if (!limit.includeLan) {
            directions += " and " + InternetAddressTest(outbound ? "DstAddr" : "SrcAddr");
        }
        directions += ')';
    }
    return directions.empty() ? std::string{} :
        "!loopback and (tcp or udp) and (" + directions + ')';
}

CaptureFilter BuildCaptureFilter() {
    std::unordered_map<std::string, Policy> managedPolicies;
    GlobalLimit globalLimit;
    {
        std::shared_lock<std::shared_mutex> lock(gPolicyMutex);
        globalLimit = gGlobalLimit;
        managedPolicies.reserve(gPolicies.size());
        for (const auto& [path, policy] : gPolicies) {
            if (policy.uploadBps != 0 || policy.downloadBps != 0) {
                managedPolicies.emplace(path, policy);
            }
        }
    }
    if (managedPolicies.empty() && !globalLimit.Active()) return {};
    // A direction the whole-PC limit captures completely needs no port tests, so
    // the filter stays the same while connections come and go.
    const bool portUploads = globalLimit.uploadBps == 0 || !globalLimit.includeLan;
    const bool portDownloads = globalLimit.downloadBps == 0 || !globalLimit.includeLan;

    std::unordered_set<UINT16> tcpUploadSet;
    std::unordered_set<UINT16> tcpDownloadSet;
    std::unordered_set<UINT16> udpUploadSet;
    std::unordered_set<UINT16> udpDownloadSet;
    std::unordered_map<std::uint32_t, std::pair<std::string, Policy>> routeOwners;
    {
        std::shared_lock<std::shared_mutex> lock(gFlowMutex);
        for (const auto& [key, path] : gFlowPaths) {
            const auto managed = managedPolicies.find(path);
            if (managed == managedPolicies.end()) continue;
            UINT8 protocol = 0;
            UINT16 port = 0;
            if (!ParseFlowLocalPort(key, protocol, port)) continue;
            const Policy& policy = managed->second;
            routeOwners.insert_or_assign(CaptureRouteKey(protocol, port),
                std::make_pair(path, policy));
            if (protocol == IPPROTO_TCP) {
                if (policy.uploadBps != 0 && portUploads) tcpUploadSet.insert(port);
                if (policy.downloadBps != 0 && portDownloads) tcpDownloadSet.insert(port);
            } else {
                if (policy.uploadBps != 0 && portUploads) udpUploadSet.insert(port);
                if (policy.downloadBps != 0 && portDownloads) udpDownloadSet.insert(port);
            }
        }
    }

    auto sortedPorts = [](const std::unordered_set<UINT16>& ports) {
        std::vector<UINT16> sorted(ports.begin(), ports.end());
        std::sort(sorted.begin(), sorted.end());
        return sorted;
    };
    const std::vector<UINT16> tcpUpload = sortedPorts(tcpUploadSet);
    const std::vector<UINT16> tcpDownload = sortedPorts(tcpDownloadSet);
    const std::vector<UINT16> udpUpload = sortedPorts(udpUploadSet);
    const std::vector<UINT16> udpDownload = sortedPorts(udpDownloadSet);
    const std::string tcp = PortFilterClause("tcp", tcpUpload, tcpDownload);
    const std::string udp = PortFilterClause("udp", udpUpload, udpDownload);
    auto state = std::make_shared<CaptureState>();
    state->global = globalLimit;
    state->routes.reserve(routeOwners.size());
    for (const auto& [key, owner] : routeOwners) {
        state->routes.emplace(key, CaptureRoute{
            owner.first, owner.first + "|up", owner.first + "|down",
            owner.second, GetTrafficStat(owner.first)});
    }
    CaptureFilter result;
    result.portCount = state->routes.size();
    result.state = std::move(state);
    std::string expression;
    for (const std::string& clause : {GlobalFilterClause(globalLimit), tcp, udp}) {
        if (clause.empty()) continue;
        if (!expression.empty()) expression += " or ";
        expression += '(' + clause + ')';
    }
    if (!expression.empty()) result.expression = std::move(expression);
    return result;
}

void ConfigureNetworkHandle(HANDLE handle) {
    WinDivertSetParam(handle, WINDIVERT_PARAM_QUEUE_LENGTH,
        WINDIVERT_PARAM_QUEUE_LENGTH_MAX);
    WinDivertSetParam(handle, WINDIVERT_PARAM_QUEUE_TIME,
        WINDIVERT_PARAM_QUEUE_TIME_MAX);
    WinDivertSetParam(handle, WINDIVERT_PARAM_QUEUE_SIZE,
        WINDIVERT_PARAM_QUEUE_SIZE_MAX);
}

HANDLE BorrowNetworkHandle() {
    std::lock_guard<std::mutex> lock(gNetworkHandleMutex);
    if (gNetworkHandle == INVALID_HANDLE_VALUE) return INVALID_HANDLE_VALUE;
    ++gNetworkHandleUsers[gNetworkHandle];
    return gNetworkHandle;
}

void ReturnNetworkHandle(HANDLE handle) {
    if (handle == INVALID_HANDLE_VALUE) return;
    std::lock_guard<std::mutex> lock(gNetworkHandleMutex);
    const auto current = gNetworkHandleUsers.find(handle);
    if (current == gNetworkHandleUsers.end()) return;
    if (--current->second == 0) {
        gNetworkHandleUsers.erase(current);
        gNetworkHandleReleased.notify_all();
    }
}

// Only the capture manager (and start-up, before it runs) installs filters.
std::string gInstalledExpression;

bool InstallCaptureFilter(const CaptureFilter& filter, DWORD& errorCode) {
    if (filter.expression == gInstalledExpression &&
            !gCaptureFallback.load(std::memory_order_relaxed)) {
        // Same packets, only different owners or rates: keep the open handle.
        std::atomic_store_explicit(&gCaptureState, filter.state,
            std::memory_order_release);
        gCapturePortCount.store(filter.portCount, std::memory_order_relaxed);
        gCaptureActive.store(filter.portCount != 0, std::memory_order_relaxed);
        gCaptureGlobal.store(filter.state->global.Active(), std::memory_order_relaxed);
        return true;
    }
    bool fallback = false;
    HANDLE replacement = WinDivertOpen(filter.expression.c_str(),
        WINDIVERT_LAYER_NETWORK, 0, 0);
    if (replacement == INVALID_HANDLE_VALUE && filter.expression != "false") {
        // Keep policies functional if a very large generated filter exceeds a
        // WinDivert limit. Telemetry makes this exceptional catch-all visible.
        replacement = WinDivertOpen("tcp or udp", WINDIVERT_LAYER_NETWORK, 0, 0);
        fallback = replacement != INVALID_HANDLE_VALUE;
    }
    if (replacement == INVALID_HANDLE_VALUE) {
        errorCode = GetLastError();
        gCaptureRebuildFailures.fetch_add(1, std::memory_order_relaxed);
        return false;
    }
    ConfigureNetworkHandle(replacement);

    HANDLE previous = INVALID_HANDLE_VALUE;
    {
        std::lock_guard<std::mutex> lock(gNetworkHandleMutex);
        std::atomic_store_explicit(&gCaptureState, filter.state,
            std::memory_order_release);
        previous = gNetworkHandle;
        gNetworkHandle = replacement;
        gCapturePortCount.store(filter.portCount, std::memory_order_relaxed);
        gCaptureFilterBytes.store(filter.expression.size(), std::memory_order_relaxed);
        gCaptureActive.store(filter.portCount != 0, std::memory_order_relaxed);
        gCaptureGlobal.store(filter.state->global.Active(), std::memory_order_relaxed);
        gCaptureFallback.store(fallback, std::memory_order_relaxed);
    }
    gInstalledExpression = filter.expression;
    if (previous != INVALID_HANDLE_VALUE) {
        WinDivertShutdown(previous, WINDIVERT_SHUTDOWN_RECV);
        std::unique_lock<std::mutex> lock(gNetworkHandleMutex);
        gNetworkHandleReleased.wait(lock, [previous] {
            return gNetworkHandleUsers.find(previous) == gNetworkHandleUsers.end();
        });
        lock.unlock();
        WinDivertClose(previous);
    }
    return true;
}

void RequestCaptureRebuild() {
    gCaptureRequestGeneration.fetch_add(1, std::memory_order_release);
    gCaptureRequestChanged.notify_one();
}

void CaptureManagerLoop() {
    std::uint64_t applied = gCaptureAppliedGeneration.load(std::memory_order_acquire);
    while (gRunning.load()) {
        std::unique_lock<std::mutex> lock(gCaptureRequestMutex);
        gCaptureRequestChanged.wait(lock, [&] {
            return !gRunning.load() ||
                gCaptureRequestGeneration.load(std::memory_order_acquire) != applied;
        });
        if (!gRunning.load()) break;
        std::uint64_t requested =
            gCaptureRequestGeneration.load(std::memory_order_acquire);
        // Flow creation is bursty. A short debounce avoids repeatedly replacing
        // the kernel filter while a browser opens several parallel connections.
        while (gCaptureRequestChanged.wait_for(lock, std::chrono::milliseconds(20),
                [&] {
                    return !gRunning.load() ||
                        gCaptureRequestGeneration.load(std::memory_order_acquire) != requested;
                })) {
            if (!gRunning.load()) break;
            requested = gCaptureRequestGeneration.load(std::memory_order_acquire);
        }
        lock.unlock();
        if (!gRunning.load()) break;
        DWORD errorCode = ERROR_SUCCESS;
        if (InstallCaptureFilter(BuildCaptureFilter(), errorCode)) {
            applied = requested;
            gCaptureAppliedGeneration.store(applied, std::memory_order_release);
        }
    }
}

void SendNow(const std::vector<std::uint8_t>& bytes, const WINDIVERT_ADDRESS& address) {
    if (bytes.empty()) return;
    const HANDLE handle = BorrowNetworkHandle();
    if (handle == INVALID_HANDLE_VALUE) return;
    WinDivertSend(handle, bytes.data(), static_cast<UINT>(bytes.size()), nullptr, &address);
    ReturnNetworkHandle(handle);
}

void SendBatch(const std::uint8_t* bytes, std::size_t byteLength,
    const WINDIVERT_ADDRESS* addresses, std::size_t addressCount) {
    if (bytes == nullptr || byteLength == 0 || addresses == nullptr ||
            addressCount == 0) return;
    const HANDLE handle = BorrowNetworkHandle();
    if (handle == INVALID_HANDLE_VALUE) return;
    UINT sent = 0;
    if (!WinDivertSendEx(handle, bytes, static_cast<UINT>(byteLength), &sent,
        0, addresses, static_cast<UINT>(addressCount *
            sizeof(WINDIVERT_ADDRESS)), nullptr) || sent != byteLength) {
        gSendFailures.fetch_add(1, std::memory_order_relaxed);
    }
    ReturnNetworkHandle(handle);
}

void SendBatch(const std::vector<std::uint8_t>& bytes,
    const std::vector<WINDIVERT_ADDRESS>& addresses) {
    SendBatch(bytes.data(), bytes.size(), addresses.data(), addresses.size());
}

void FlowLoop() {
    while (gRunning.load()) {
        WINDIVERT_ADDRESS address{};
        if (!WinDivertRecv(gFlowHandle, nullptr, 0, nullptr, &address)) {
            if (!gRunning.load()) break;
            continue;
        }
        const std::string key = FlowKey(address);
        if (key.empty()) continue;
        if (address.Event == WINDIVERT_EVENT_FLOW_ESTABLISHED) {
            const std::string path = ProcessPath(address.Flow.ProcessId);
            const std::string endpoint = address.Flow.Protocol == IPPROTO_UDP
                ? EndpointKey(address.Flow.Protocol, FormatAddress(address.Flow.LocalAddr,
                    address.IPv6 != 0), address.Flow.LocalPort)
                : std::string{};
            StoreFlow(key, endpoint, path);
            if (!path.empty()) {
                gObservedFlows.fetch_add(1, std::memory_order_relaxed);
                std::shared_lock<std::shared_mutex> lock(gPolicyMutex);
                if (gPolicies.find(path) != gPolicies.end()) RequestCaptureRebuild();
            }
        } else if (address.Event == WINDIVERT_EVENT_FLOW_DELETED) {
            std::string path;
            {
                std::unique_lock<std::shared_mutex> lock(gFlowMutex);
                const auto existing = gFlowPaths.find(key);
                if (existing != gFlowPaths.end()) {
                    path = existing->second;
                    gFlowPaths.erase(existing);
                }
            }
            if (!path.empty()) {
                std::shared_lock<std::shared_mutex> lock(gPolicyMutex);
                if (gPolicies.find(path) != gPolicies.end()) RequestCaptureRebuild();
            }
        }
    }
}

// Identifies a flow inside one shaper for fair queueing. A 64-bit FNV-1a hash
// of the 5-tuple and direction avoids formatting addresses into strings for
// every queued packet; a collision only merges two flows into one bucket.
std::uint64_t FlowHash(UINT8 protocol, const WINDIVERT_IPHDR* ip,
    const WINDIVERT_IPV6HDR* ipv6, UINT16 sourcePort, UINT16 destinationPort,
    bool outbound) {
    std::uint64_t hash = 1469598103934665603ull;
    auto mix = [&hash](const void* data, std::size_t length) {
        const auto* bytes = static_cast<const std::uint8_t*>(data);
        for (std::size_t index = 0; index < length; ++index) {
            hash ^= bytes[index];
            hash *= 1099511628211ull;
        }
    };
    const std::uint8_t direction = outbound ? 1u : 0u;
    mix(&protocol, sizeof(protocol));
    mix(&direction, sizeof(direction));
    if (ip != nullptr) {
        mix(&ip->SrcAddr, sizeof(ip->SrcAddr));
        mix(&ip->DstAddr, sizeof(ip->DstAddr));
    } else if (ipv6 != nullptr) {
        mix(ipv6->SrcAddr, sizeof(ipv6->SrcAddr));
        mix(ipv6->DstAddr, sizeof(ipv6->DstAddr));
    }
    mix(&sourcePort, sizeof(sourcePort));
    mix(&destinationPort, sizeof(destinationPort));
    return hash;
}

void CountDelivered(TrafficStat* traffic, bool outbound, std::uint64_t bytes) {
    (outbound ? gDeliveredUploadBytes : gDeliveredDownloadBytes).fetch_add(
        bytes, std::memory_order_relaxed);
    if (traffic == nullptr) return;
    if (outbound) traffic->uploadBytes.fetch_add(bytes, std::memory_order_relaxed);
    else traffic->downloadBytes.fetch_add(bytes, std::memory_order_relaxed);
}

// A VPN carries the same data twice on this PC: once inside its tunnel adapter and
// once, encrypted, on the real one. Only the real one counts toward the whole-PC
// limit, otherwise a VPN would run at half the chosen speed.
bool IsTunnelInterface(UINT32 index) {
    struct Entry {
        bool tunnel = false;
        std::chrono::steady_clock::time_point checked;
    };
    static std::unordered_map<UINT32, Entry> cache; // receive thread only
    const auto now = std::chrono::steady_clock::now();
    const auto known = cache.find(index);
    if (known != cache.end() && now - known->second.checked < std::chrono::seconds(30)) {
        return known->second.tunnel;
    }
    MIB_IF_ROW2 row{};
    row.InterfaceIndex = index;
    const bool tunnel = GetIfEntry2(&row) == NO_ERROR &&
        (row.Type == IF_TYPE_TUNNEL || row.Type == IF_TYPE_PROP_VIRTUAL);
    cache[index] = Entry{tunnel, now};
    return tunnel;
}

std::chrono::nanoseconds SendTime(std::size_t bytes, std::uint64_t rate) {
    return std::chrono::nanoseconds((std::max)(1ull,
        (static_cast<std::uint64_t>(bytes) * 8000000000ull + rate - 1ull) / rate));
}

// The functions below run with gQueueMutex held.

// Lets a packet through at once when nothing waits in front of it and the shaper
// has the allowance for it.
bool TakeFastPath(ShaperQueue& shaper, std::uint64_t rate, std::size_t packetLength,
    std::chrono::steady_clock::time_point now) {
    const std::uint64_t burstMs = gPacingBurstMs.load(std::memory_order_relaxed);
    const std::uint64_t capacity = (std::max)(
        static_cast<std::uint64_t>(kMaximumTransmissionUnit),
        ((rate / 8ull) * burstMs) / 1000ull);
    if (shaper.rate != rate || shaper.tokenCapacity != capacity ||
            shaper.tokenUpdated.time_since_epoch().count() == 0) {
        shaper.rate = rate;
        shaper.tokenCapacity = capacity;
        shaper.tokens = capacity;
        shaper.tokenUpdated = now;
    } else if (now > shaper.tokenUpdated) {
        const std::uint64_t elapsedMicros = (std::min)(
            burstMs * 1000ull,
            static_cast<std::uint64_t>((std::max)(0ll,
                std::chrono::duration_cast<std::chrono::microseconds>(
                    now - shaper.tokenUpdated).count())));
        const std::uint64_t added = ((rate / 8ull) * elapsedMicros) / 1000000ull;
        shaper.tokens = (std::min)(capacity, shaper.tokens + added);
        shaper.tokenUpdated = now;
    }
    if (shaper.bytes != 0 || shaper.sending || shaper.tokens < packetLength) return false;
    shaper.tokens -= packetLength;
    // Immediate and queued sends spend the same allowance; counting them apart
    // would let traffic near the limit run well above it.
    shaper.nextSend = (std::max)(shaper.nextSend, now) + SendTime(packetLength, rate);
    return true;
}

// Makes room in a full shaper by dropping from its longest queue, so one large
// download cannot push out everyone else's packets. Returns false when the
// arriving packet belongs to that queue and should be dropped itself.
bool DropFromLongestFlow(ShaperQueue& shaper, std::uint64_t arrivingFlow) {
    auto longest = shaper.flows.end();
    for (auto current = shaper.flows.begin(); current != shaper.flows.end(); ++current) {
        if (longest == shaper.flows.end() ||
                current->second.bytes > longest->second.bytes) longest = current;
    }
    if (longest == shaper.flows.end() || longest->first == arrivingFlow ||
            longest->second.packets.size() < 2) return false;
    const std::size_t droppedBytes = longest->second.packets.back().bytes.size();
    longest->second.packets.pop_back();
    longest->second.bytes -= droppedBytes;
    shaper.bytes -= droppedBytes;
    gQueuedBytes -= droppedBytes;
    gDroppedPackets.fetch_add(1, std::memory_order_relaxed);
    return true;
}

// Returns true when a scheduler has to be woken for it.
bool EnqueuePacket(ShaperQueue& shaper, std::uint64_t rate, QueuedPacket&& packet,
    std::chrono::steady_clock::time_point now) {
    const std::uint64_t burstMs = gPacingBurstMs.load(std::memory_order_relaxed);
    const std::size_t length = packet.bytes.size();
    const std::uint64_t flowKey = packet.flowKey;
    const bool wasIdle = shaper.bytes == 0;
    shaper.rate = rate;
    if (shaper.nextSend.time_since_epoch().count() == 0 ||
            shaper.nextSend + std::chrono::milliseconds(burstMs) < now) {
        shaper.nextSend = now;
    }
    const std::uint64_t bufferWindowMs = gBufferWindowMs.load(std::memory_order_relaxed);
    if (shaper.limitRate != rate || shaper.limitWindowMs != bufferWindowMs) {
        const long double rateWindow = (static_cast<long double>(rate) / 8.0L) *
            (static_cast<long double>(bufferWindowMs) / 1000.0L);
        shaper.queueLimit = (std::min)(kMaxQueuedBytesPerShaper,
            (std::max)(kMaximumTransmissionUnit * 4u,
                static_cast<std::size_t>(rateWindow)));
        shaper.limitRate = rate;
        shaper.limitWindowMs = bufferWindowMs;
    }
    // An empty shaper always takes one packet: Windows hands over up to 64 KB at
    // once, which can be more than a slow limit's whole queue.
    while (!wasIdle && shaper.bytes + length > shaper.queueLimit) {
        if (!DropFromLongestFlow(shaper, flowKey)) {
            gDroppedPackets.fetch_add(1, std::memory_order_relaxed);
            return false;
        }
    }
    if (gQueuedBytes + length > kMaxQueuedBytes) {
        gDroppedPackets.fetch_add(1, std::memory_order_relaxed);
        return false;
    }
    FlowQueue& flow = shaper.flows[flowKey];
    if (flow.packets.empty()) shaper.activeFlows.push_back(flowKey);
    gQueuedBytes += length;
    shaper.bytes += length;
    if (wasIdle) {
        const auto coalesceMicros = (std::max)(200ull,
            (std::min)(1000ull, burstMs * 100ull));
        shaper.batchReady = now + std::chrono::microseconds(coalesceMicros);
    }
    flow.bytes += length;
    packet.enqueued = now;
    flow.packets.push_back(std::move(packet));
    // A busy shaper already has a scheduler timed to its next send; only a newly
    // active one needs a wake-up.
    return wasIdle;
}

ShaperQueue& GlobalShaper(bool outbound) {
    ShaperQueue& shaper = gShapers[outbound ? kGlobalUploadShaper : kGlobalDownloadShaper];
    shaper.global = true;
    return shaper;
}

void ReceiveLoop() {
    struct PacketView {
        const std::uint8_t* bytes = nullptr;
        UINT length = 0;
        WINDIVERT_ADDRESS address{};
    };
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    std::vector<std::uint8_t> packets(kReceiveBufferBytes);
    std::vector<WINDIVERT_ADDRESS> addresses(kReceiveBatchSize);
    std::vector<PacketView> forwarded;
    std::vector<std::uint8_t> forwardedBytes;
    std::vector<WINDIVERT_ADDRESS> forwardedAddresses;
    forwarded.reserve(kReceiveBatchSize);
    forwardedBytes.reserve(kReceiveBatchSize * kMaximumTransmissionUnit);
    forwardedAddresses.reserve(kReceiveBatchSize);
    while (gRunning.load()) {
        const HANDLE handle = BorrowNetworkHandle();
        if (handle == INVALID_HANDLE_VALUE) {
            std::this_thread::yield();
            continue;
        }
        UINT received = 0;
        UINT addressLength = static_cast<UINT>(
            addresses.size() * sizeof(WINDIVERT_ADDRESS));
        const BOOL receiveSucceeded = WinDivertRecvEx(handle, packets.data(),
                static_cast<UINT>(packets.size()), &received, 0, addresses.data(),
                &addressLength, nullptr);
        ReturnNetworkHandle(handle);
        if (!receiveSucceeded) {
            if (!gRunning.load()) break;
            continue;
        }
        const std::size_t addressCount = addressLength / sizeof(WINDIVERT_ADDRESS);
        gReceiveBatches.fetch_add(1, std::memory_order_relaxed);
        gReceivedPackets.fetch_add(addressCount, std::memory_order_relaxed);
        const auto state = std::atomic_load_explicit(&gCaptureState,
            std::memory_order_acquire);
        forwarded.clear();
        bool wakeScheduler = false;
        std::size_t parsedPackets = 0;

        const std::uint8_t* currentPacket = packets.data();
        UINT remaining = received;
        for (std::size_t packetIndex = 0;
                packetIndex < addressCount && remaining != 0; ++packetIndex) {
            PWINDIVERT_IPHDR ip = nullptr;
            PWINDIVERT_IPV6HDR ipv6 = nullptr;
            PWINDIVERT_TCPHDR tcp = nullptr;
            PWINDIVERT_UDPHDR udp = nullptr;
            UINT8 protocol = 0;
            UINT payloadLength = 0;
            PVOID nextPacket = nullptr;
            UINT nextLength = 0;
            if (!WinDivertHelperParsePacket(currentPacket, remaining, &ip, &ipv6,
                    &protocol, nullptr, nullptr, &tcp, &udp, nullptr, &payloadLength,
                    &nextPacket, &nextLength)) break;
            const UINT packetLength = remaining - nextLength;
            const WINDIVERT_ADDRESS& address = addresses[packetIndex];
            ++parsedPackets;
            auto forwardPacket = [&]() {
                forwarded.push_back(PacketView{currentPacket, packetLength, address});
            };

            if ((tcp == nullptr && udp == nullptr) || payloadLength == 0) {
                forwardPacket();
                currentPacket = static_cast<const std::uint8_t*>(nextPacket);
                remaining = nextLength;
                continue;
            }
            gPayloadPackets.fetch_add(1, std::memory_order_relaxed);
            const UINT16 sourcePort = ntohs(tcp != nullptr ? tcp->SrcPort : udp->SrcPort);
            const UINT16 destinationPort = ntohs(
                tcp != nullptr ? tcp->DstPort : udp->DstPort);
            const UINT16 localPort = address.Outbound ? sourcePort : destinationPort;
            const bool outbound = address.Outbound != 0;
            const auto routeEntry = state->routes.find(CaptureRouteKey(protocol, localPort));
            const CaptureRoute* route = routeEntry == state->routes.end() ?
                nullptr : &routeEntry->second;
            std::uint64_t globalRate = state->global.Rate(outbound);
            if (globalRate != 0 && (address.Loopback ||
                    (!state->global.includeLan && IsLocalRemote(ip, ipv6, outbound)) ||
                    IsTunnelInterface(address.Network.IfIdx))) {
                globalRate = 0;
            }
            if (route != nullptr) {
                gRouteCacheHits.fetch_add(1, std::memory_order_relaxed);
                gMappedPackets.fetch_add(1, std::memory_order_relaxed);
            } else if (!state->global.Active()) {
                gRouteCacheMisses.fetch_add(1, std::memory_order_relaxed);
            }
            const std::uint64_t appRate = route == nullptr ? 0 :
                (outbound ? route->policy.uploadBps : route->policy.downloadBps);
            TrafficStat* const traffic = route == nullptr ? nullptr : route->traffic;
            if (route != nullptr || globalRate != 0) {
                gPolicyMatchedPackets.fetch_add(1, std::memory_order_relaxed);
            }
            if (appRate == 0 && globalRate == 0) {
                if (route != nullptr) CountDelivered(traffic, outbound, packetLength);
                forwardPacket();
                currentPacket = static_cast<const std::uint8_t*>(nextPacket);
                remaining = nextLength;
                continue;
            }

            const auto now = std::chrono::steady_clock::now();
            bool useFastPath = true;
            {
                std::lock_guard<std::mutex> lock(gQueueMutex);
                auto hold = [&](ShaperQueue& shaper, std::uint64_t rate, bool globalPending) {
                    useFastPath = false;
                    QueuedPacket packet;
                    packet.bytes.assign(currentPacket, currentPacket + packetLength);
                    packet.address = address;
                    packet.traffic = traffic;
                    packet.flowKey = FlowHash(protocol, ip, ipv6, sourcePort,
                        destinationPort, outbound);
                    packet.globalPending = globalPending;
                    if (EnqueuePacket(shaper, rate, std::move(packet), now)) {
                        wakeScheduler = true;
                    }
                    gQueuedPolicyPackets.fetch_add(1, std::memory_order_relaxed);
                };
                if (appRate != 0) {
                    ShaperQueue& shaper = gShapers[outbound ?
                        route->uploadShaperKey : route->downloadShaperKey];
                    if (!TakeFastPath(shaper, appRate, packetLength, now)) {
                        hold(shaper, appRate, globalRate != 0);
                    }
                }
                if (useFastPath && globalRate != 0) {
                    ShaperQueue& shaper = GlobalShaper(outbound);
                    if (!TakeFastPath(shaper, globalRate, packetLength, now)) {
                        hold(shaper, globalRate, false);
                    }
                }
            }
            if (useFastPath) {
                gFastPathPackets.fetch_add(1, std::memory_order_relaxed);
                CountDelivered(traffic, outbound, packetLength);
                forwardPacket();
            }
            currentPacket = static_cast<const std::uint8_t*>(nextPacket);
            remaining = nextLength;
        }
        if (!forwarded.empty()) {
            if (forwarded.size() == addressCount && parsedPackets == addressCount) {
                SendBatch(packets.data(), received, addresses.data(), addressCount);
            } else {
                forwardedBytes.clear();
                forwardedAddresses.clear();
                std::size_t totalBytes = 0;
                for (const PacketView& packet : forwarded) totalBytes += packet.length;
                forwardedBytes.reserve(totalBytes);
                for (const PacketView& packet : forwarded) {
                    forwardedBytes.insert(forwardedBytes.end(), packet.bytes,
                        packet.bytes + packet.length);
                    forwardedAddresses.push_back(packet.address);
                }
                SendBatch(forwardedBytes, forwardedAddresses);
            }
        }
        if (wakeScheduler) gQueueChanged.notify_one();
    }
}

bool CoDelShouldDrop(FlowQueue& flow, std::chrono::steady_clock::time_point now) {
    if (flow.packets.empty()) return false;
    const QueuedPacket& packet = flow.packets.front();
    const bool queueIsShort = flow.bytes <= packet.bytes.size() + kMaximumTransmissionUnit;
    const auto target = std::chrono::milliseconds(
        gCoDelTargetMs.load(std::memory_order_relaxed));
    const auto interval = std::chrono::milliseconds(
        gCoDelIntervalMs.load(std::memory_order_relaxed));
    const auto minimumDropSpacing = std::chrono::milliseconds(
        gDropSpacingMs.load(std::memory_order_relaxed));
    if (now - packet.enqueued < target || queueIsShort) {
        flow.firstAboveTarget = {};
        flow.dropping = false;
        flow.dropCount = 0;
        return false;
    }
    if (flow.firstAboveTarget.time_since_epoch().count() == 0) {
        flow.firstAboveTarget = now + interval;
        return false;
    }
    if (now < flow.firstAboveTarget) return false;
    if (!flow.dropping) {
        flow.dropping = true;
        flow.dropCount = 1;
        flow.nextDrop = now + interval;
        return true;
    }
    if (now < flow.nextDrop) return false;
    ++flow.dropCount;
    const long double divisor = std::sqrt(static_cast<long double>(flow.dropCount));
    const auto controlledSpacing =
        std::chrono::duration_cast<std::chrono::steady_clock::duration>(
            std::chrono::duration<long double>(
                std::chrono::duration<long double>(interval).count() / divisor));
    flow.nextDrop = now + (std::max)(
        controlledSpacing,
        std::chrono::duration_cast<std::chrono::steady_clock::duration>(
            minimumDropSpacing));
    return true;
}

bool TakeNextPacket(ShaperQueue& shaper,
    const std::chrono::steady_clock::time_point now, QueuedPacket& item) {
    while (!shaper.activeFlows.empty()) {
        const std::uint64_t flowKey = shaper.activeFlows.front();
        shaper.activeFlows.pop_front();
        auto current = shaper.flows.find(flowKey);
        if (current == shaper.flows.end()) continue;
        FlowQueue& flow = current->second;
        while (gRunning.load() && CoDelShouldDrop(flow, now)) {
            QueuedPacket& dropped = flow.packets.front();
            const std::size_t droppedBytes = dropped.bytes.size();
            flow.packets.pop_front();
            flow.bytes -= droppedBytes;
            shaper.bytes -= droppedBytes;
            gQueuedBytes -= droppedBytes;
            gDroppedPackets.fetch_add(1, std::memory_order_relaxed);
            gAqmDroppedPackets.fetch_add(1, std::memory_order_relaxed);
            if (flow.packets.empty()) break;
        }
        if (flow.packets.empty()) {
            shaper.flows.erase(current);
            continue;
        }
        item = std::move(flow.packets.front());
        flow.packets.pop_front();
        const std::size_t sentBytes = item.bytes.size();
        flow.bytes -= sentBytes;
        shaper.bytes -= sentBytes;
        gQueuedBytes -= sentBytes;
        if (flow.packets.empty()) shaper.flows.erase(current);
        else shaper.activeFlows.push_back(flowKey);
        return true;
    }
    return false;
}

void SchedulerLoop() {
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    std::unique_lock<std::mutex> lock(gQueueMutex);
    std::vector<QueuedPacket> sendItems;
    std::vector<std::uint8_t> sendBytes;
    std::vector<WINDIVERT_ADDRESS> sendAddresses;
    sendItems.reserve(kSchedulerBatchSize);
    sendBytes.reserve(kSchedulerBatchSize * kMaximumTransmissionUnit);
    sendAddresses.reserve(kSchedulerBatchSize);
    while (gRunning.load() || gQueuedBytes != 0) {
        if (gQueuedBytes == 0) {
            gQueueChanged.wait(lock, [] { return !gRunning.load() || gQueuedBytes != 0; });
            continue;
        }
        const auto now = std::chrono::steady_clock::now();
        auto selected = gShapers.end();
        auto due = (std::chrono::steady_clock::time_point::max)();
        const auto pacingBurst = std::chrono::milliseconds(
            gPacingBurstMs.load(std::memory_order_relaxed));
        for (auto current = gShapers.begin(); current != gShapers.end(); ++current) {
            if (current->second.activeFlows.empty() || current->second.sending) continue;
            auto candidate = current->second.nextSend;
            if (candidate.time_since_epoch().count() == 0 || !gRunning.load()) {
                candidate = now;
            } else {
                candidate -= pacingBurst;
                if (candidate < now) candidate = now;
            }
            if (gRunning.load() &&
                    current->second.batchReady.time_since_epoch().count() != 0 &&
                    candidate < current->second.batchReady) {
                candidate = current->second.batchReady;
            }
            if (candidate < due) {
                due = candidate;
                selected = current;
            }
        }
        if (selected == gShapers.end()) {
            gQueueChanged.wait(lock);
            continue;
        }
        if (gRunning.load() && due > now) {
            gQueueChanged.wait_until(lock, due);
            continue;
        }

        ShaperQueue& shaper = selected->second;
        if (shaper.nextSend.time_since_epoch().count() == 0 ||
                shaper.nextSend + pacingBurst < now) {
            shaper.nextSend = now;
        }
        sendItems.clear();
        const auto burstDeadline = now + pacingBurst;
        while (sendItems.size() < kSchedulerBatchSize &&
                (!gRunning.load() || shaper.rate == 0 ||
                    shaper.nextSend <= burstDeadline)) {
            QueuedPacket item;
            if (!TakeNextPacket(shaper, now, item)) break;
            const std::size_t packetBytes = item.bytes.size();
            sendItems.push_back(std::move(item));
            if (gRunning.load() && shaper.rate != 0) {
                shaper.nextSend += SendTime(packetBytes, shaper.rate);
                shaper.tokens = 0;
                shaper.tokenUpdated = (std::max)(now, shaper.nextSend);
            } else {
                shaper.nextSend = now;
            }
        }
        if (sendItems.empty()) continue;
        shaper.batchReady = shaper.bytes == 0 ?
            std::chrono::steady_clock::time_point{} : now;
        if (!shaper.global && gRunning.load()) {
            // Past their application's cap, these still share the whole-PC limit.
            std::size_t kept = 0;
            for (QueuedPacket& item : sendItems) {
                const bool outbound = item.address.Outbound != 0;
                ShaperQueue* next = item.globalPending ? &GlobalShaper(outbound) : nullptr;
                if (next != nullptr && next->rate != 0) {
                    item.globalPending = false;
                    EnqueuePacket(*next, next->rate, std::move(item), now);
                } else {
                    if (&sendItems[kept] != &item) sendItems[kept] = std::move(item);
                    ++kept;
                }
            }
            sendItems.resize(kept);
            // This thread goes straight back to the scheduler and times the
            // whole-PC shaper itself.
            if (sendItems.empty()) continue;
        }
        shaper.sending = true;
        gSchedulerBatches.fetch_add(1, std::memory_order_relaxed);
        gScheduledPackets.fetch_add(sendItems.size(), std::memory_order_relaxed);
        lock.unlock();
        sendBytes.clear();
        sendAddresses.clear();
        for (const auto& item : sendItems) {
            sendBytes.insert(sendBytes.end(), item.bytes.begin(), item.bytes.end());
            sendAddresses.push_back(item.address);
        }
        SendBatch(sendBytes, sendAddresses);
        for (const auto& item : sendItems) {
            CountDelivered(item.traffic, item.address.Outbound != 0, item.bytes.size());
        }
        lock.lock();
        shaper.sending = false;
        // This thread loops straight back to the scheduler, so one other
        // waiter is enough to pick up any shaper that became due meanwhile.
        gQueueChanged.notify_one();
    }
    // Stopping with packets still queued: whoever sends the last one has to
    // release the workers still waiting for more.
    lock.unlock();
    gQueueChanged.notify_all();
}

bool StartEngine(DWORD& errorCode) {
    gFlowHandle = WinDivertOpen("tcp or udp", WINDIVERT_LAYER_FLOW, 100,
        WINDIVERT_FLAG_SNIFF | WINDIVERT_FLAG_RECV_ONLY);
    if (gFlowHandle == INVALID_HANDLE_VALUE) {
        errorCode = GetLastError();
        return false;
    }
    // Start idle. The capture manager replaces this with a filter containing
    // only ports owned by executables that have active bandwidth policies.
    gNetworkHandle = WinDivertOpen("false", WINDIVERT_LAYER_NETWORK, 0, 0);
    if (gNetworkHandle == INVALID_HANDLE_VALUE) {
        errorCode = GetLastError();
        WinDivertClose(gFlowHandle);
        gFlowHandle = INVALID_HANDLE_VALUE;
        return false;
    }
    ConfigureNetworkHandle(gNetworkHandle);
    return true;
}

void StopEngine() {
    if (!gRunning.exchange(false)) return;
    if (gFlowHandle != INVALID_HANDLE_VALUE) WinDivertShutdown(gFlowHandle, WINDIVERT_SHUTDOWN_BOTH);
    if (gNetworkHandle != INVALID_HANDLE_VALUE) WinDivertShutdown(gNetworkHandle, WINDIVERT_SHUTDOWN_RECV);
    // Passing through the locks means no thread can miss this between checking
    // gRunning and going to sleep.
    { std::lock_guard<std::mutex> lock(gCaptureRequestMutex); }
    gCaptureRequestChanged.notify_all();
    { std::lock_guard<std::mutex> lock(gQueueMutex); }
    gQueueChanged.notify_all();
}

std::string TrafficResponse() {
    const auto now = std::chrono::steady_clock::now();
    std::unique_lock<std::shared_mutex> lock(gTrafficMutex);
    const long double seconds = gTrafficSampleTime.time_since_epoch().count() == 0 ?
        1.0L : (std::max)(0.001L,
            std::chrono::duration<long double>(now - gTrafficSampleTime).count());
    gTrafficSampleTime = now;
    std::ostringstream output;
    output << "{\"ok\":true,\"intervalMs\":" <<
        static_cast<std::uint64_t>(seconds * 1000.0L) << ",\"items\":[";
    bool first = true;
    for (auto& [path, traffic] : gTraffic) {
        const std::uint64_t uploadBytes =
            traffic.uploadBytes.load(std::memory_order_relaxed);
        const std::uint64_t downloadBytes =
            traffic.downloadBytes.load(std::memory_order_relaxed);
        const std::uint64_t uploadDelta = uploadBytes - traffic.previousUploadBytes;
        const std::uint64_t downloadDelta = downloadBytes - traffic.previousDownloadBytes;
        traffic.previousUploadBytes = uploadBytes;
        traffic.previousDownloadBytes = downloadBytes;
        if (!first) output << ',';
        first = false;
        output << "{\"pathHex\":\"" << EncodeHex(path) <<
            "\",\"uploadBps\":" <<
            static_cast<std::uint64_t>(static_cast<long double>(uploadDelta) / seconds) <<
            ",\"downloadBps\":" <<
            static_cast<std::uint64_t>(static_cast<long double>(downloadDelta) / seconds) <<
            ",\"uploadBytes\":" << uploadBytes <<
            ",\"downloadBytes\":" << downloadBytes << '}';
    }
    output << "]}";
    return output.str();
}

std::string HandleCommand(const std::string& command) {
    if (command == "STATUS") {
        std::shared_lock<std::shared_mutex> policyLock(gPolicyMutex);
        std::lock_guard<std::mutex> queueLock(gQueueMutex);
        std::size_t activeFlows = 0;
        const auto now = std::chrono::steady_clock::now();
        auto longestWait = std::chrono::steady_clock::duration::zero();
        for (const auto& [key, shaper] : gShapers) {
            activeFlows += shaper.flows.size();
            for (const auto& [flowKey, flow] : shaper.flows) {
                if (!flow.packets.empty()) {
                    longestWait = (std::max)(longestWait,
                        now - flow.packets.front().enqueued);
                }
            }
        }
        const bool captureGlobal = gCaptureGlobal.load(std::memory_order_relaxed);
        const std::uint64_t batches = gReceiveBatches.load(std::memory_order_relaxed);
        const std::uint64_t packets = gReceivedPackets.load(std::memory_order_relaxed);
        const std::uint64_t schedulerBatches =
            gSchedulerBatches.load(std::memory_order_relaxed);
        const std::uint64_t scheduledPackets =
            gScheduledPackets.load(std::memory_order_relaxed);
        const bool captureActive = gCaptureActive.load(std::memory_order_relaxed);
        const bool captureFallback = gCaptureFallback.load(std::memory_order_relaxed);
        const char* captureMode = captureFallback ? "fallback-all" :
            (captureGlobal ? "whole-pc" : (captureActive ? "policy-flows" : "idle"));
        return "{\"ok\":true,\"running\":true,\"backend\":\"WinDivert 2.2.2\",\"queueMode\":\"FQ-CoDel\",\"policies\":" +
            std::to_string(gPolicies.size()) + ",\"queuedBytes\":" + std::to_string(gQueuedBytes) +
            ",\"captureMode\":\"" + captureMode + "\"" +
            ",\"captureActive\":" + (captureActive ? "true" : "false") +
            ",\"unmanagedBypass\":" + (captureFallback || captureGlobal ? "false" : "true") +
            ",\"globalUploadBps\":" + std::to_string(gGlobalLimit.uploadBps) +
            ",\"globalDownloadBps\":" + std::to_string(gGlobalLimit.downloadBps) +
            ",\"globalIncludeLan\":" + (gGlobalLimit.includeLan ? "true" : "false") +
            ",\"uploadBytes\":" +
            std::to_string(gDeliveredUploadBytes.load(std::memory_order_relaxed)) +
            ",\"downloadBytes\":" +
            std::to_string(gDeliveredDownloadBytes.load(std::memory_order_relaxed)) +
            ",\"queueDelayUs\":" + std::to_string(
                std::chrono::duration_cast<std::chrono::microseconds>(longestWait).count()) +
            ",\"capturePorts\":" +
            std::to_string(gCapturePortCount.load(std::memory_order_relaxed)) +
            ",\"captureFilterBytes\":" +
            std::to_string(gCaptureFilterBytes.load(std::memory_order_relaxed)) +
            ",\"captureRebuildFailures\":" +
            std::to_string(gCaptureRebuildFailures.load(std::memory_order_relaxed)) +
            ",\"activeShapers\":" + std::to_string(gShapers.size()) +
            ",\"activeFlows\":" + std::to_string(activeFlows) +
            ",\"droppedPackets\":" +
            std::to_string(gDroppedPackets.load(std::memory_order_relaxed)) +
            ",\"coalescedPackets\":" +
            std::to_string(gCoalescedPackets.load(std::memory_order_relaxed)) +
            ",\"routeCacheHits\":" +
            std::to_string(gRouteCacheHits.load(std::memory_order_relaxed)) +
            ",\"routeCacheMisses\":" +
            std::to_string(gRouteCacheMisses.load(std::memory_order_relaxed)) +
            ",\"sendFailures\":" +
            std::to_string(gSendFailures.load(std::memory_order_relaxed)) +
            ",\"aqmDroppedPackets\":" +
            std::to_string(gAqmDroppedPackets.load(std::memory_order_relaxed)) +
            ",\"receiveBatches\":" + std::to_string(batches) +
            ",\"receivedPackets\":" + std::to_string(packets) +
            ",\"receiveWorkers\":" + std::to_string(kReceiveWorkerCount) +
            ",\"averageBatchSize\":" +
            std::to_string(batches == 0 ? 0 : packets / batches) +
            ",\"schedulerBatches\":" + std::to_string(schedulerBatches) +
            ",\"scheduledPackets\":" + std::to_string(scheduledPackets) +
            ",\"fastPathPackets\":" +
            std::to_string(gFastPathPackets.load(std::memory_order_relaxed)) +
            ",\"queuedPolicyPackets\":" +
            std::to_string(gQueuedPolicyPackets.load(std::memory_order_relaxed)) +
            ",\"schedulerWorkers\":" + std::to_string(kSchedulerWorkerCount) +
            ",\"averageSchedulerBatchSize\":" +
            std::to_string(schedulerBatches == 0 ? 0 :
                scheduledPackets / schedulerBatches) +
            ",\"coDelTargetMs\":" + std::to_string(gCoDelTargetMs.load()) +
            ",\"coDelIntervalMs\":" + std::to_string(gCoDelIntervalMs.load()) +
            ",\"dropSpacingMs\":" + std::to_string(gDropSpacingMs.load()) +
            ",\"pacingBurstMs\":" + std::to_string(gPacingBurstMs.load()) +
            ",\"bufferWindowMs\":" + std::to_string(gBufferWindowMs.load()) +
            ",\"observedFlows\":" + std::to_string(gObservedFlows.load(std::memory_order_relaxed)) +
            ",\"payloadPackets\":" + std::to_string(gPayloadPackets.load(std::memory_order_relaxed)) +
            ",\"mappedPackets\":" + std::to_string(gMappedPackets.load(std::memory_order_relaxed)) +
            ",\"policyMatchedPackets\":" + std::to_string(gPolicyMatchedPackets.load(std::memory_order_relaxed)) + "}";
    }
    if (command == "TRAFFIC") return TrafficResponse();
    if (command.rfind("CONFIG\t", 0) == 0) {
        std::istringstream input(command.substr(7));
        std::string token;
        std::uint64_t values[5]{};
        try {
            for (std::size_t index = 0; index < 5; ++index) {
                if (!std::getline(input, token, '\t')) {
                    return "{\"ok\":false,\"error\":\"Incomplete packet engine configuration.\"}";
                }
                values[index] = std::stoull(token);
            }
        } catch (...) {
            return "{\"ok\":false,\"error\":\"Invalid packet engine configuration.\"}";
        }
        gCoDelTargetMs.store((std::max)(1ull, (std::min)(100ull, values[0])));
        gCoDelIntervalMs.store((std::max)(100ull, (std::min)(30000ull, values[1])));
        gDropSpacingMs.store((std::max)(50ull, (std::min)(15000ull, values[2])));
        gPacingBurstMs.store((std::max)(1ull, (std::min)(25ull, values[3])));
        gBufferWindowMs.store((std::max)(100ull, (std::min)(10000ull, values[4])));
        return "{\"ok\":true}";
    }
    if (command.rfind("SYNC\t", 0) == 0) {
        std::string error;
        if (!LoadPolicies(Utf8ToWide(command.substr(5)), error)) {
            return "{\"ok\":false,\"error\":\"" + error + "\"}";
        }
        RequestCaptureRebuild();
        return "{\"ok\":true}";
    }
    if (command == "STOP") {
        StopEngine();
        return "{\"ok\":true}";
    }
    return "{\"ok\":false,\"error\":\"Unknown command\"}";
}

bool BuildPipeSecurity(SECURITY_ATTRIBUTES& attributes,
    PSECURITY_DESCRIPTOR& descriptor) {
    HANDLE token = nullptr;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return false;
    DWORD required = 0;
    GetTokenInformation(token, TokenUser, nullptr, 0, &required);
    std::vector<BYTE> buffer(required);
    if (required == 0 || !GetTokenInformation(token, TokenUser, buffer.data(), required,
            &required)) {
        CloseHandle(token);
        return false;
    }
    CloseHandle(token);
    const auto* tokenUser = reinterpret_cast<const TOKEN_USER*>(buffer.data());
    LPWSTR sidText = nullptr;
    if (!ConvertSidToStringSidW(tokenUser->User.Sid, &sidText)) return false;
    const std::wstring sddl = L"D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;" +
        std::wstring(sidText) + L")S:(ML;;NW;;;LW)";
    LocalFree(sidText);
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.c_str(),
            SDDL_REVISION_1, &descriptor, nullptr)) return false;
    attributes.nLength = sizeof(attributes);
    attributes.lpSecurityDescriptor = descriptor;
    attributes.bInheritHandle = FALSE;
    return true;
}

void PipeLoop() {
    SECURITY_ATTRIBUTES attributes{};
    PSECURITY_DESCRIPTOR descriptor = nullptr;
    if (!BuildPipeSecurity(attributes, descriptor)) {
        StopEngine();
        return;
    }
    while (gRunning.load()) {
        HANDLE pipe = CreateNamedPipeW(kPipeName, PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT |
                PIPE_REJECT_REMOTE_CLIENTS,
            1, 8192, 8192, 0, &attributes);
        if (pipe == INVALID_HANDLE_VALUE) {
            StopEngine();
            LocalFree(descriptor);
            return;
        }
        const BOOL connected = ConnectNamedPipe(pipe, nullptr) ? TRUE :
            (GetLastError() == ERROR_PIPE_CONNECTED);
        if (!connected) {
            CloseHandle(pipe);
            continue;
        }
        char buffer[8192]{};
        DWORD read = 0;
        std::string command;
        if (ReadFile(pipe, buffer, sizeof(buffer) - 1, &read, nullptr) && read != 0) {
            command.assign(buffer, buffer + read);
            while (!command.empty() && (command.back() == '\n' || command.back() == '\r')) command.pop_back();
        }
        const std::string response = HandleCommand(command) + "\n";
        DWORD written = 0;
        WriteFile(pipe, response.data(), static_cast<DWORD>(response.size()), &written, nullptr);
        FlushFileBuffers(pipe);
        DisconnectNamedPipe(pipe);
        CloseHandle(pipe);
    }
    LocalFree(descriptor);
}

void ParentLoop(DWORD parentProcessId) {
    HANDLE parent = OpenProcess(SYNCHRONIZE, FALSE, parentProcessId);
    if (parent == nullptr) return;
    while (gRunning.load()) {
        const DWORD result = WaitForSingleObject(parent, 250);
        if (result == WAIT_TIMEOUT) continue;
        if (result == WAIT_OBJECT_0 && gRunning.load()) {
            if (WaitNamedPipeW(kPipeName, 2000)) {
                HANDLE pipe = CreateFileW(kPipeName, GENERIC_READ | GENERIC_WRITE, 0,
                    nullptr, OPEN_EXISTING, 0, nullptr);
                if (pipe != INVALID_HANDLE_VALUE) {
                    constexpr char command[] = "STOP\n";
                    DWORD written = 0;
                    WriteFile(pipe, command, static_cast<DWORD>(sizeof(command) - 1),
                        &written, nullptr);
                    CloseHandle(pipe);
                }
            }
        }
        break;
    }
    CloseHandle(parent);
}

std::wstring NormalizeDriverPath(std::wstring value) {
    if (value.size() >= 2 && value.front() == L'"' && value.back() == L'"') {
        value = value.substr(1, value.size() - 2);
    }
    if (value.rfind(L"\\??\\", 0) == 0) value.erase(0, 4);
    std::wstring full(32768, L'\0');
    const DWORD length = GetFullPathNameW(value.c_str(), static_cast<DWORD>(full.size()),
        full.data(), nullptr);
    if (length == 0 || length >= full.size()) return value;
    full.resize(length);
    return full;
}

void UnloadOwnedDriver() {
    std::wstring module(32768, L'\0');
    const DWORD moduleLength = GetModuleFileNameW(nullptr, module.data(),
        static_cast<DWORD>(module.size()));
    if (moduleLength == 0 || moduleLength >= module.size()) return;
    module.resize(moduleLength);
    const std::size_t separator = module.find_last_of(L"\\/");
    if (separator == std::wstring::npos) return;
    const std::wstring expected = NormalizeDriverPath(
        module.substr(0, separator + 1) + L"WinDivert64.sys");

    SC_HANDLE manager = OpenSCManagerW(nullptr, nullptr, SC_MANAGER_CONNECT);
    if (manager == nullptr) return;
    SC_HANDLE service = OpenServiceW(manager, L"WinDivert",
        SERVICE_QUERY_CONFIG | SERVICE_QUERY_STATUS | SERVICE_STOP | DELETE);
    if (service == nullptr) {
        CloseServiceHandle(manager);
        return;
    }
    DWORD required = 0;
    QueryServiceConfigW(service, nullptr, 0, &required);
    std::vector<BYTE> buffer(required);
    bool owned = false;
    if (required != 0 && QueryServiceConfigW(service,
            reinterpret_cast<LPQUERY_SERVICE_CONFIGW>(buffer.data()), required,
            &required)) {
        const auto* config = reinterpret_cast<const QUERY_SERVICE_CONFIGW*>(buffer.data());
        const std::wstring actual = NormalizeDriverPath(config->lpBinaryPathName);
        owned = CompareStringOrdinal(actual.c_str(), -1, expected.c_str(), -1, TRUE) ==
            CSTR_EQUAL;
    }
    if (owned) {
        SERVICE_STATUS status{};
        ControlService(service, SERVICE_CONTROL_STOP, &status);
        for (int attempt = 0; attempt < 40; ++attempt) {
            SERVICE_STATUS_PROCESS current{};
            DWORD bytes = 0;
            if (!QueryServiceStatusEx(service, SC_STATUS_PROCESS_INFO,
                    reinterpret_cast<LPBYTE>(&current), sizeof(current), &bytes) ||
                current.dwCurrentState == SERVICE_STOPPED) break;
            Sleep(100);
        }
        DeleteService(service);
    }
    CloseServiceHandle(service);
    CloseServiceHandle(manager);
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc >= 2 && std::wstring(argv[1]) == L"--version") {
        std::cout << "Pulse Network Engine 1.0.0 (WinDivert 2.2.2, FQ-CoDel)\n";
        return 0;
    }
    if (argc >= 3 && std::wstring(argv[1]) == L"--validate-policies") {
        std::string validationError;
        if (!LoadPolicies(argv[2], validationError)) {
            std::cerr << validationError << "\n";
            return 3;
        }
        std::shared_lock<std::shared_mutex> lock(gPolicyMutex);
        std::cout << "valid policies: " << gPolicies.size() << "\n";
        if (gGlobalLimit.Active()) {
            std::cout << "whole-PC limit: up " << gGlobalLimit.uploadBps << " down " <<
                gGlobalLimit.downloadBps << (gGlobalLimit.includeLan ? "" : " (internet only)") << "\n";
        }
        return 0;
    }
    if (argc < 3 || std::wstring(argv[1]) != L"--policies") {
        std::cerr << "usage: PulseNetworkEngine.exe --policies <file> [--parent-pid <pid>]\n";
        return 2;
    }
    DWORD parentProcessId = 0;
    for (int index = 3; index + 1 < argc; ++index) {
        if (std::wstring(argv[index]) == L"--parent-pid") {
            try { parentProcessId = static_cast<DWORD>(std::stoul(argv[index + 1])); }
            catch (...) { parentProcessId = 0; }
            break;
        }
    }
    std::string loadError;
    if (!LoadPolicies(argv[2], loadError)) {
        std::cerr << loadError << "\n";
        return 3;
    }
    DWORD errorCode = ERROR_SUCCESS;
    if (!StartEngine(errorCode)) {
        std::cerr << "WinDivert could not start (Windows error " << errorCode << ").\n";
        return static_cast<int>(errorCode == 0 ? 4 : errorCode);
    }

    SeedExistingConnections();
    DWORD captureError = ERROR_SUCCESS;
    if (!InstallCaptureFilter(BuildCaptureFilter(), captureError)) {
        std::cerr << "WinDivert policy filter could not start (Windows error " <<
            captureError << ").\n";
        StopEngine();
        WinDivertClose(gNetworkHandle);
        gNetworkHandle = INVALID_HANDLE_VALUE;
        WinDivertClose(gFlowHandle);
        gFlowHandle = INVALID_HANDLE_VALUE;
        UnloadOwnedDriver();
        return static_cast<int>(captureError == 0 ? 4 : captureError);
    }

    // Shaped traffic is paced in millisecond steps. The default 15.6 ms
    // timer makes timed waits overshoot, so schedulers would otherwise have to
    // be woken by every received batch to keep up.
    timeBeginPeriod(1);
    std::thread captureThread(CaptureManagerLoop);
    std::thread flowThread(FlowLoop);
    std::vector<std::thread> receiveThreads;
    receiveThreads.reserve(kReceiveWorkerCount);
    for (std::size_t index = 0; index < kReceiveWorkerCount; ++index) {
        receiveThreads.emplace_back(ReceiveLoop);
    }
    std::vector<std::thread> schedulerThreads;
    schedulerThreads.reserve(kSchedulerWorkerCount);
    for (std::size_t index = 0; index < kSchedulerWorkerCount; ++index) {
        schedulerThreads.emplace_back(SchedulerLoop);
    }
    std::thread parentThread;
    if (parentProcessId != 0) parentThread = std::thread(ParentLoop, parentProcessId);
    PipeLoop();
    StopEngine();
    captureThread.join();
    flowThread.join();
    for (auto& receiveThread : receiveThreads) receiveThread.join();
    for (auto& schedulerThread : schedulerThreads) schedulerThread.join();
    if (parentThread.joinable()) parentThread.join();
    if (gNetworkHandle != INVALID_HANDLE_VALUE) {
        WinDivertClose(gNetworkHandle);
        gNetworkHandle = INVALID_HANDLE_VALUE;
    }
    if (gFlowHandle != INVALID_HANDLE_VALUE) {
        WinDivertClose(gFlowHandle);
        gFlowHandle = INVALID_HANDLE_VALUE;
    }
    timeEndPeriod(1);
    UnloadOwnedDriver();
    return 0;
}
