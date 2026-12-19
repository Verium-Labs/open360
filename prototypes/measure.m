// macOS only. Launch a test binary with --bench before invoking this sampler.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <libproc.h>
#import <mach/mach_time.h>
#import <unistd.h>

static void check(int status) {
    if (status) {
        fprintf(stderr, "Measurement failed (%d). Check Accessibility permission.\n", status);
        exit(1);
    }
}

static void set(AXUIElementRef window, CFStringRef key, AXValueType type, void *val) {
    AXValueRef x = AXValueCreate(type, val);
    check(AXUIElementSetAttributeValue(window, key, x));
    CFRelease(x);
}

int main(int argc, char **argv) {
  @autoreleasepool {
    setbuf(stdout, NULL);
    if (argc != 2) return 1;
    int pid = atoi(argv[1]);
    NSString *name = [NSRunningApplication runningApplicationWithProcessIdentifier:pid].executableURL.lastPathComponent;
    if (![@[@"open360-iced", @"open360-wgpu", @"open360-slint", @"open360-egui", @"open360-appkit", @"open360-nsh", @"open360-rune", @"open360-runecpu"] containsObject:name]) return 1;
    AXUIElementRef app = AXUIElementCreateApplication(pid);
    CFArrayRef wins = NULL;
    check(AXUIElementCopyAttributeValue(app, kAXWindowsAttribute, (CFTypeRef*)&wins));
    if (CFArrayGetCount(wins) != 1) return 1;
    AXUIElementRef w = CFArrayGetValueAtIndex(wins, 0);
    CGPoint origin = {40,60};
    CGSize full = {1160,870};
    set(w, kAXPositionAttribute, kAXValueCGPointType, &origin);
    set(w, kAXSizeAttribute, kAXValueCGSizeType, &full);
    sleep(3);
    mach_timebase_info_data_t tb;
    mach_timebase_info(&tb);
    double start = NSProcessInfo.processInfo.systemUptime;
    double initialCPU = 0, initialTime = 0, peak = 0;
    int updates = 0;
    for (int i = -60; i <= 540; i++) {
        // Skip missed intermediate updates, always reach each endpoint.
        if (i > 0 && i < 360 && i%60 != 0) {
            int due = (int)((NSProcessInfo.processInfo.systemUptime - start)*60) - 60;
            i = MAX(i, MIN(due, (i/60 + 1)*60 - 1));
        }
        struct rusage_info_v4 r = {};
        check(proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t*)&r));
        double now = NSProcessInfo.processInfo.systemUptime;
        double cpu = (r.ri_user_time + r.ri_system_time) * (double)tb.numer / tb.denom / 1e9;
        double mb = r.ri_phys_footprint / 1048576.;
        if (i == 0) {
            printf("Idle %.2f MiB\n", mb);
            initialCPU = cpu;
            initialTime = now;
        }
        if (i > 0 && i % 60 == 0 && i <= 360) {
            AXValueRef actual = NULL;
            CGSize s = {};
            check(AXUIElementCopyAttributeValue(w, kAXSizeAttribute, (CFTypeRef*)&actual));
            AXValueGetValue(actual, kAXValueCGSizeType, &s);
            CFRelease(actual);
            printf("Step %d %.0fx%.0f %.2f MiB\n", i, s.width, s.height, mb);
        }
        if (i >= 0 && i < 360) {
            double t = abs(60 - (i%120 + 1)) / 60.;
            CGSize size = {800 + 360*t, 560 + 310*t};
            set(w, kAXSizeAttribute, kAXValueCGSizeType, &size);
            updates++;
            peak = fmax(peak, mb);
        }
        if (i == 360) {
            start = now - 7;
            printf("%d resize requests\n", updates);
            printf("Peak %.2f MiB, CPU %.1f%% of a core over %.2fs\n",
                   fmax(peak,mb), 100*(cpu-initialCPU)/(now-initialTime), now-initialTime);
        }
        if (i == 540) {
            printf("Settled %.2f MiB\n", mb);
            break;
        }
        double dt = start + (i+61)/60. - NSProcessInfo.processInfo.systemUptime;
        if (dt > 0) usleep(dt*1e6);
    }
    AXUIElementRef close = NULL;
    check(AXUIElementCopyAttributeValue(w, kAXCloseButtonAttribute, (CFTypeRef*)&close));
    check(AXUIElementPerformAction(close, kAXPressAction));
    sleep(3);
    struct rusage_info_v4 r = {};
    if (proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t*)&r)) {
        if (kill(pid, 0) == -1 && errno == ESRCH) {
            puts("Closed: process exited");
            return 0;
        }
        perror("Closed footprint");
        return 1;
    }
    printf("Closed %.2f MiB\n", r.ri_phys_footprint / 1048576.);
  }
}
