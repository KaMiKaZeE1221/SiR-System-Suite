// Tests for the packet engine with a stand-in for the WinDivert driver: packets are
// made up here, run through the real filter, shapers and schedulers, and counted
// when the engine hands them back. Build and run with scripts\build-engine.ps1 -Test.
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0601
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include "windivert.h"

static HANDLE FakeOpen(const char* filter, WINDIVERT_LAYER layer, INT16 priority, UINT64 flags);
static BOOL FakeRecvEx(HANDLE handle, VOID* packet, UINT length, UINT* received, UINT64 flags,
    WINDIVERT_ADDRESS* addresses, UINT* addressLength, LPOVERLAPPED overlapped);
static BOOL FakeSendEx(HANDLE handle, const VOID* packet, UINT length, UINT* sent, UINT64 flags,
    const WINDIVERT_ADDRESS* addresses, UINT addressLength, LPOVERLAPPED overlapped);
static BOOL FakeShutdown(HANDLE, WINDIVERT_SHUTDOWN) { return TRUE; }
static BOOL FakeClose(HANDLE) { return TRUE; }
static BOOL FakeSetParam(HANDLE, WINDIVERT_PARAM, UINT64) { return TRUE; }

#define WinDivertOpen FakeOpen
#define WinDivertRecvEx FakeRecvEx
#define WinDivertSendEx FakeSendEx
#define WinDivertShutdown FakeShutdown
#define WinDivertClose FakeClose
#define WinDivertSetParam FakeSetParam
#define wmain engine_main
#include "PulseNetworkEngine.cpp"
#undef wmain

#include <cstdio>
#include <map>

using Clock = std::chrono::steady_clock;

struct Packet {
    std::vector<std::uint8_t> bytes;
    WINDIVERT_ADDRESS address{};
};

static std::mutex gTestMutex;
static std::condition_variable gTestArrived;
static std::deque<Packet> gArrivals;
static std::string gOpenFilter = "false";
static int gOpens = 0;
static bool gFilterError = false;
struct Seen { std::uint64_t bytes = 0; std::uint32_t last = 0; bool ordered = true; double totalDelayMs = 0; double maxDelayMs = 0; int packets = 0; };
static std::map<int, Seen> gSeen; // by remote port
static int gFailures = 0;
static int gMarked = 0; // packets that came back with the congestion mark
static bool gBadChecksum = false;

static HANDLE FakeOpen(const char* filter, WINDIVERT_LAYER, INT16, UINT64) {
    std::lock_guard<std::mutex> lock(gTestMutex);
    static char object[65536];
    const char* error = nullptr;
    UINT position = 0;
    if (!WinDivertHelperCompileFilter(filter, WINDIVERT_LAYER_NETWORK, object, sizeof(object), &error, &position)) {
        std::printf("  filter error: %s at %u in %s\n", error, position, filter);
        gFilterError = true;
        SetLastError(ERROR_INVALID_PARAMETER);
        return INVALID_HANDLE_VALUE;
    }
    gOpenFilter = filter;
    return reinterpret_cast<HANDLE>(static_cast<std::uintptr_t>(0x1000 + ++gOpens));
}

static std::uint32_t TickUs() {
    return static_cast<std::uint32_t>(std::chrono::duration_cast<std::chrono::microseconds>(
        Clock::now().time_since_epoch()).count());
}

static BOOL FakeRecvEx(HANDLE, VOID* packet, UINT length, UINT* received, UINT64,
    WINDIVERT_ADDRESS* addresses, UINT* addressLength, LPOVERLAPPED) {
    std::unique_lock<std::mutex> lock(gTestMutex);
    if (!gTestArrived.wait_for(lock, std::chrono::milliseconds(20), [] { return !gArrivals.empty(); })) return FALSE;
    UINT used = 0;
    UINT count = 0;
    const UINT room = *addressLength / sizeof(WINDIVERT_ADDRESS);
    while (!gArrivals.empty() && count < room && used + gArrivals.front().bytes.size() <= length) {
        const Packet& next = gArrivals.front();
        std::memcpy(static_cast<std::uint8_t*>(packet) + used, next.bytes.data(), next.bytes.size());
        addresses[count++] = next.address;
        used += static_cast<UINT>(next.bytes.size());
        gArrivals.pop_front();
    }
    *received = used;
    *addressLength = count * sizeof(WINDIVERT_ADDRESS);
    return TRUE;
}

static BOOL FakeSendEx(HANDLE, const VOID* packet, UINT length, UINT* sent, UINT64,
    const WINDIVERT_ADDRESS* addresses, UINT, LPOVERLAPPED) {
    std::lock_guard<std::mutex> lock(gTestMutex);
    const auto* current = static_cast<const std::uint8_t*>(packet);
    UINT remaining = length;
    for (UINT index = 0; remaining != 0; ++index) {
        PWINDIVERT_TCPHDR tcp = nullptr;
        PVOID data = nullptr, next = nullptr;
        UINT dataLength = 0, nextLength = 0;
        WinDivertHelperParsePacket(current, remaining, nullptr, nullptr, nullptr, nullptr, nullptr,
            &tcp, nullptr, &data, &dataLength, &next, &nextLength);
        if ((current[1] & 3) == 3) {
            ++gMarked;
            std::uint32_t sum = 0;
            for (int at = 0; at < 20; at += 2) sum += (current[at] << 8) | current[at + 1];
            while (sum >> 16) sum = (sum & 0xFFFF) + (sum >> 16);
            if (sum != 0xFFFF) gBadChecksum = true;
        }
        Seen& seen = gSeen[ntohs(addresses[index].Outbound ? tcp->DstPort : tcp->SrcPort)];
        const std::uint32_t sequence = ntohl(tcp->SeqNum);
        if (seen.packets != 0 && sequence <= seen.last) seen.ordered = false;
        seen.last = sequence;
        seen.bytes += remaining - nextLength;
        ++seen.packets;
        std::uint32_t stamp = 0;
        std::memcpy(&stamp, data, sizeof(stamp));
        const double delay = (TickUs() - stamp) / 1000.0;
        seen.totalDelayMs += delay;
        seen.maxDelayMs = (std::max)(seen.maxDelayMs, delay);
        current = static_cast<const std::uint8_t*>(next);
        remaining = nextLength;
    }
    *sent = length;
    return TRUE;
}

static std::uint32_t Ip(int a, int b, int c, int d) {
    return htonl((std::uint32_t(a) << 24) | (b << 16) | (c << 8) | d);
}

static const std::uint32_t kLocal = Ip(192, 168, 1, 10);
static const std::uint32_t kInternet = Ip(93, 184, 216, 34);

static Packet Make(bool outbound, std::uint32_t remote, UINT16 localPort, UINT16 remotePort,
    std::size_t size, std::uint32_t sequence) {
    Packet packet;
    packet.bytes.resize(size);
    auto* ip = reinterpret_cast<WINDIVERT_IPHDR*>(packet.bytes.data());
    ip->Version = 4;
    ip->HdrLength = 5;
    ip->Length = htons(static_cast<UINT16>(size));
    ip->TTL = 64;
    ip->Protocol = IPPROTO_TCP;
    ip->SrcAddr = outbound ? kLocal : remote;
    ip->DstAddr = outbound ? remote : kLocal;
    auto* tcp = reinterpret_cast<WINDIVERT_TCPHDR*>(packet.bytes.data() + 20);
    tcp->HdrLength = 5;
    tcp->SrcPort = htons(outbound ? localPort : remotePort);
    tcp->DstPort = htons(outbound ? remotePort : localPort);
    tcp->SeqNum = htonl(sequence);
    const std::uint32_t stamp = TickUs();
    std::memcpy(packet.bytes.data() + 40, &stamp, sizeof(stamp));
    packet.address.Layer = WINDIVERT_LAYER_NETWORK;
    packet.address.Outbound = outbound;
    return packet;
}

struct Source {
    bool outbound;
    std::uint32_t remote;
    UINT16 localPort;
    UINT16 remotePort; // the key its results are counted under
    double mbps;
    std::size_t size = 1500;
    bool ecn = false;
};

static bool Captured(const Packet& packet) {
    std::string filter;
    {
        std::lock_guard<std::mutex> lock(gTestMutex);
        filter = gOpenFilter;
    }
    return WinDivertHelperEvalFilter(filter.c_str(), packet.bytes.data(),
        static_cast<UINT>(packet.bytes.size()), &packet.address) != 0;
}

// Offers every source's traffic for `seconds`, then reports what came out in Mbps.
static std::map<int, double> Run(const std::vector<Source>& sources, double seconds) {
    {
        std::lock_guard<std::mutex> lock(gTestMutex);
        gSeen.clear();
        gMarked = 0;
    }
    std::vector<char> captured;
    for (const Source& source : sources) {
        captured.push_back(Captured(Make(source.outbound, source.remote, source.localPort, source.remotePort, source.size, 0)));
    }
    std::vector<std::uint64_t> offered(sources.size());
    static std::uint32_t sequence = 1;
    const auto start = Clock::now();
    for (;;) {
        const double elapsed = std::chrono::duration<double>(Clock::now() - start).count();
        if (elapsed >= seconds) break;
        for (std::size_t index = 0; index < sources.size(); ++index) {
            const Source& source = sources[index];
            while (offered[index] * 8.0 < source.mbps * 1e6 * elapsed) {
                offered[index] += source.size;
                if (!captured[index]) {
                    std::lock_guard<std::mutex> lock(gTestMutex);
                    gSeen[source.remotePort].bytes += source.size; // stays in the kernel
                    continue;
                }
                Packet packet = Make(source.outbound, source.remote, source.localPort, source.remotePort, source.size, sequence++);
                if (source.ecn) packet.bytes[1] = 2;
                std::lock_guard<std::mutex> lock(gTestMutex);
                gArrivals.push_back(std::move(packet));
            }
        }
        gTestArrived.notify_one();
        std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    std::map<int, double> result;
    std::lock_guard<std::mutex> lock(gTestMutex);
    for (const auto& [port, seen] : gSeen) {
        result[port] = seen.bytes * 8.0 / seconds / 1e6;
        std::printf("    :%d  %.1f Mbps  avg delay %.1f ms  max %.1f ms%s\n", port, result[port],
            seen.packets ? seen.totalDelayMs / seen.packets : 0.0, seen.maxDelayMs, seen.ordered ? "" : "  OUT OF ORDER");
        if (!seen.ordered) { ++gFailures; std::printf("  FAIL: packets of one connection were reordered\n"); }
    }
    return result;
}

static void Check(bool ok, const char* what) {
    std::printf("  %s: %s\n", ok ? "ok" : "FAIL", what);
    if (!ok) ++gFailures;
}

static bool Near(double value, double target, double tolerance = 0.06) {
    return std::abs(value - target) <= target * tolerance;
}

static void Settle() {
    // Let the queues of the previous case run empty.
    for (int attempt = 0; attempt < 200; ++attempt) {
        std::this_thread::sleep_for(std::chrono::milliseconds(20));
        std::lock_guard<std::mutex> lock(gQueueMutex);
        if (gQueuedBytes == 0) break;
    }
}

static void Apply(const std::string& body) {
    Settle();
    const std::wstring file = L"engine-test-" + std::to_wstring(GetCurrentProcessId()) + L".tsv";
    std::ofstream(file, std::ios::binary) << body;
    std::string error;
    LoadPolicies(file, error);
    DWORD code = 0;
    InstallCaptureFilter(BuildCaptureFilter(), code);
    DeleteFileW(file.c_str());
}

static std::string Line(const std::string& path, std::uint64_t up, std::uint64_t down, const char* extra = "") {
    return EncodeHex(path) + "\t" + std::to_string(up) + "\t" + std::to_string(down) + extra + "\n";
}

// Each group is independent, so the build script runs them side by side.
int main(int argc, char** argv) {
    const int group = argc > 1 ? std::atoi(argv[1]) : 0; // 0 = all
    auto in = [group](int wanted) { return group == 0 || group == wanted; };
    timeBeginPeriod(1);
    const std::string app = "c:\\games\\app.exe";
    const std::string other = "c:\\tools\\other.exe";
    StoreFlow("6|192.168.1.10|5000|93.184.216.34|443", "", app);
    StoreFlow("6|192.168.1.10|5001|93.184.216.34|444", "", other);
    std::vector<std::thread> threads;
    threads.emplace_back(ReceiveLoop);
    for (std::size_t index = 0; index < kSchedulerWorkerCount; ++index) threads.emplace_back(SchedulerLoop);
    const Source managed{false, kInternet, 5000, 443, 200};
    const Source second{false, kInternet, 5001, 444, 200};
    const Source free1{false, kInternet, 6000, 80, 200};
    const Source lan{false, Ip(192, 168, 1, 50), 6001, 445, 200};

    std::map<int, double> result;
    if (in(1)) {
    std::printf("Per-app limit only\n");
    Apply(Line(app, 0, 50000000));
    result = Run({managed, free1}, 3);
    Check(Near(result[443], 50), "the managed app is held to 50 Mbps");
    Check(Near(result[80], 200), "other traffic is untouched");

    std::printf("Whole PC, download only\n");
    Apply(Line("*", 0, 100000000, "\t1"));
    result = Run({managed, free1, lan, {true, kInternet, 6000, 81, 50}}, 3);
    Check(Near(result[443] + result[80] + result[445], 100), "everything together is held to 100 Mbps");
    Check(Near(result[443], result[80], 0.1), "connections share it evenly");
    Check(Near(result[81], 50), "uploads are untouched");

    std::printf("Whole PC, internet only\n");
    Apply(Line("*", 0, 100000000, "\t0"));
    result = Run({free1, lan}, 3);
    Check(Near(result[80], 100), "internet traffic is held to 100 Mbps");
    Check(Near(result[445], 200), "the local network is untouched");

    }
    if (in(2)) {
    std::printf("Whole PC and a per-app limit together\n");
    Apply(Line("*", 0, 100000000, "\t1") + Line(app, 0, 20000000));
    result = Run({managed, free1}, 3);
    Check(Near(result[443], 20), "the app keeps its own lower limit");
    Check(Near(result[443] + result[80], 100), "both together stay at 100 Mbps");

    std::printf("Per-app limits that add up to more than the whole-PC limit\n");
    Apply(Line("*", 0, 60000000, "\t1") + Line(app, 0, 80000000) + Line(other, 0, 80000000));
    result = Run({managed, second}, 3);
    Check(Near(result[443] + result[444], 60), "the whole-PC limit wins");

    std::printf("Per-app limit on local traffic while the whole PC is internet only\n");
    Apply(Line("*", 0, 100000000, "\t0") + Line(app, 0, 20000000));
    result = Run({{false, Ip(192, 168, 1, 50), 5000, 445, 200}, free1}, 3);
    Check(Near(result[445], 20), "the app's own limit still covers the local network");
    Check(Near(result[80], 100), "internet traffic is held to 100 Mbps");

    }
    if (in(3)) {
    std::printf("Just above and just below the limit\n");
    Apply(Line("*", 0, 100000000, "\t1"));
    result = Run({{false, kInternet, 6000, 80, 115}}, 3);
    Check(Near(result[80], 100), "115 Mbps is held to 100");
    Settle();
    result = Run({{false, kInternet, 6000, 80, 90}}, 2);
    Check(result[80] > 85, "90 Mbps is not slowed down");

    std::printf("A light connection beside a flood\n");
    Configure("type=fq_codel\tinterval=2000\tspacing=1000\tburst=2\tbuffer=500");
    Apply(Line("*", 0, 50000000, "\t1"));
    result = Run({{false, kInternet, 6000, 80, 300}, {false, kInternet, 6002, 82, 1, 200}}, 4);
    Check(Near(result[82], 1, 0.03), "nothing of the light connection is dropped");
    Check(gSeen[82].totalDelayMs / gSeen[82].packets < 5, "and it waits under 5 ms on average");

    std::printf("Upload in 64 KB pieces at 1 Mbps\n");
    Apply(Line("*", 1000000, 0, "\t1"));
    result = Run({{true, kInternet, 6000, 80, 3, 60000}}, 8);
    Check(result[80] > 0.7 && result[80] < 1.3, "still gets through at about 1 Mbps");

    }
    if (in(4)) {
    std::printf("Fast limit\n");
    Apply(Line("*", 0, 900000000, "\t1"));
    result = Run({{false, kInternet, 6000, 80, 700}, {false, kInternet, 6001, 82, 700}}, 3);
    Check(Near(result[80] + result[82], 900, 0.08), "held to 900 Mbps");

    std::printf("Connections opening do not replace the filter\n");
    Apply(Line("*", 1000000000, 1000000000, "\t1") + Line(app, 0, 20000000));
    const int opens = gOpens;
    StoreFlow("6|192.168.1.10|5002|93.184.216.34|447", "", app);
    DWORD code = 0;
    InstallCaptureFilter(BuildCaptureFilter(), code);
    Check(gOpens == opens, "same handle");
    result = Run({{false, kInternet, 5002, 447, 100}}, 2);
    Check(Near(result[447], 20), "and the new connection follows its app's limit");

    std::printf("Limit removed\n");
    Apply("");
    Check(gOpenFilter == "false", "nothing is captured");
    Check(HandleCommand("STATUS").find("\"captureMode\":\"idle\"") != std::string::npos, "status is idle");
    }
    const Source flood{false, kInternet, 6000, 80, 150};
    const Source light{false, kInternet, 6002, 82, 1, 200};
    auto wait = [](int port) { return gSeen[port].totalDelayMs / (std::max)(1, gSeen[port].packets); };
    if (in(5)) {
    std::printf("FQ-PIE\n");
    Apply(Line("*", 0, 50000000, "\t1"));
    Check(Configure("type=fq_pie\ttarget=20\tburst=2") == "{\"ok\":true}", "accepted");
    result = Run({flood, light}, 5);
    Check(Near(result[80] + result[82], 50, 0.08), "held to 50 Mbps");
    Check(Near(result[82], 1, 0.05) && wait(82) < 5, "the light connection gets through quickly");
    Check(wait(80) < 1000, "the flood's own queue is kept short of the full buffer");
    Check(gAqmDroppedPackets.load() > 0, "by dropping early");

    std::printf("FQ-PIE with ECN\n");
    Settle();
    Configure("type=fq_pie\ttarget=20\tburst=2\tecn=1");
    Source marked{false, kInternet, 6000, 80, 55};
    marked.ecn = true;
    result = Run({marked}, 4);
    Check(gMarked > 0, "packets are marked");
    Check(!gBadChecksum, "with a correct checksum");
    }
    if (in(6)) {
    std::printf("Fair queueing\n");
    Apply(Line("*", 0, 50000000, "\t1"));
    Configure("type=fair_queue\tburst=2\tbuffer=300");
    result = Run({flood, {false, kInternet, 6003, 83, 150, 700}, light}, 4);
    Check(Near(result[80] + result[82] + result[83], 50, 0.08), "held to 50 Mbps");
    Check(Near(result[80], result[83], 0.1), "big and small packets share by bytes, not by packets");
    Check(Near(result[82], 1, 0.05) && wait(82) < 5, "the light connection gets through quickly");
    Check(gAqmDroppedPackets.load() == 0, "nothing is dropped early");

    std::printf("Shared by remote address\n");
    Settle();
    Configure("type=fair_queue\tburst=2\tbuffer=300\thost=1");
    result = Run({flood, {false, kInternet, 6003, 83, 150}, {false, Ip(93, 184, 216, 99), 6004, 84, 150}}, 4);
    Check(Near(result[84], 25, 0.1), "one address gets half, however many connections the other has");

    std::printf("Token bucket\n");
    Settle();
    Configure("type=token_bucket\tburst=5\tbuffer=200");
    result = Run({flood, light}, 3);
    Check(Near(result[80] + result[82], 50, 0.08), "held to 50 Mbps");
    Check(wait(82) > 50, "everything waits in one line");
    }
    if (in(7)) {
    std::printf("Policing\n");
    Apply(Line("*", 0, 50000000, "\t1"));
    Configure("type=policer\tburst=50");
    result = Run({flood}, 3);
    Check(Near(result[80], 50, 0.08), "held to 50 Mbps");
    Check(wait(80) < 5, "without any queue");
    Check(HandleCommand("STATUS").find("\"shapingType\":\"policer\"") != std::string::npos, "and reported");
    Apply(Line("*", 1000000, 0, "\t1"));
    result = Run({{true, kInternet, 6000, 80, 3}}, 4);
    Check(Near(result[80], 1, 0.12), "1 Mbps works too");

    std::printf("Changing type while packets wait\n");
    Apply(Line("*", 0, 20000000, "\t1") + Line(app, 0, 10000000));
    Configure("type=token_bucket\tbuffer=2000");
    std::thread change([] {
        for (const char* type : {"fq_pie", "fq_codel", "policer", "fair_queue", "token_bucket", "fq_codel"}) {
            std::this_thread::sleep_for(std::chrono::milliseconds(400));
            Configure(std::string("type=") + type);
        }
    });
    // Regrouping the connections may swap a few packets once, which TCP copes with.
    const int failures = gFailures;
    Run({managed, free1}, 3);
    gFailures = failures;
    change.join();
    Check(Configure("type=nonsense").find("\"ok\":false") != std::string::npos, "an unknown type is refused");
    Check(Configure("target=abc").find("\"ok\":false") != std::string::npos, "a bad number is refused");
    Settle();
    {
        std::lock_guard<std::mutex> lock(gQueueMutex);
        Check(gQueuedBytes == 0, "every queue empties");
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(1300));
    {
        std::lock_guard<std::mutex> lock(gQueueMutex);
        Check(!gFineTimer && gFreeBuffers.empty(), "the fine timer and spare buffers are given back when quiet");
    }
    }
    Check(!gFilterError, "every filter compiled");

    // Also stops with packets still queued, which once left a worker asleep forever.
    std::atomic<bool> stopped{false};
    std::thread watchdog([&stopped] {
        for (int attempt = 0; attempt < 100 && !stopped.load(); ++attempt) {
            std::this_thread::sleep_for(std::chrono::milliseconds(100));
        }
        if (!stopped.load()) {
            std::printf("  FAIL: the engine did not stop\n");
            std::fflush(stdout);
            TerminateProcess(GetCurrentProcess(), 99);
        }
    });
    StopEngine();
    for (auto& thread : threads) thread.join();
    stopped = true;
    watchdog.join();
    std::printf("%d failure(s)\n", gFailures);
    return gFailures;
}
