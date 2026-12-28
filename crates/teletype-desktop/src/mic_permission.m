// macOS permission helpers (microphone + accessibility).
//
// The AVFoundation capture-device API is the canonical, cross-version way to
// query and request microphone access. It reliably registers the app in the
// system TCC database (so it shows up in System Settings > Privacy &
// Security > Microphone) and shows the native permission prompt. The newer
// AVAudioApplication API (macOS 14+) has been observed not to register the
// app in TCC on macOS 26, which left the app permanently absent from the
// Microphone list.

#import <Foundation/Foundation.h>
#import <AVFoundation/AVFoundation.h>
#import <ApplicationServices/ApplicationServices.h>
#import <AppKit/AppKit.h>

// Returns the current mic authorization status as an int:
//   0 = notDetermined, 1 = granted, 2 = denied
int teletype_mic_authorization_status(void) {
    @autoreleasepool {
        AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
        switch (status) {
            case AVAuthorizationStatusAuthorized:
                return 1;
            case AVAuthorizationStatusDenied:
            case AVAuthorizationStatusRestricted:
                return 2;
            default:
                return 0;
        }
    }
}

// Triggers the system TCC prompt for microphone access. This is what makes
// the app appear in System Settings > Privacy & Security > Microphone.
// Non-blocking: the completion handler is a no-op.
void teletype_request_mic_permission(void) {
    @autoreleasepool {
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio
                                 completionHandler:^(BOOL granted) {
            (void)granted;
        }];
    }
}

// Returns 1 if the app is trusted for accessibility, 0 otherwise.
int teletype_accessibility_trusted(void) {
    return AXIsProcessTrusted() ? 1 : 0;
}

// Shows the system accessibility prompt that directs the user to enable the
// app in System Settings > Privacy & Security > Accessibility.
void teletype_request_accessibility_permission(void) {
    @autoreleasepool {
        CFStringRef key =
            CFStringCreateWithCString(NULL, "AXTrustedCheckOptionPrompt", kCFStringEncodingUTF8);
        const void *ks[] = {(const void *)key};
        const void *vs[] = {kCFBooleanTrue};
        CFDictionaryRef opts =
            CFDictionaryCreate(NULL, ks, vs, 1, &kCFTypeDictionaryKeyCallBacks,
                                &kCFTypeDictionaryValueCallBacks);
        CFRelease(key);
        AXIsProcessTrustedWithOptions(opts);
        CFRelease(opts);
    }
}

// Functional check: can we actually read another app's UI via the AX API?
// Targets SystemUIServer (always running) so it does not depend on a focused
// app and reflects a runtime grant even when AXIsProcessTrusted() is stale.
int teletype_tcc_accessibility_granted(void) {
    @autoreleasepool {
        // First try the focused application attribute (fast path).
        AXUIElementRef sysWide = AXUIElementCreateSystemWide();
        if (sysWide) {
            AXUIElementRef focusedApp = NULL;
            AXError err = AXUIElementCopyAttributeValue(sysWide,
                kAXFocusedApplicationAttribute, (CFTypeRef *)&focusedApp);
            if (err == kAXErrorSuccess && focusedApp) {
                CFRelease(focusedApp);
                CFRelease(sysWide);
                return 1;
            }
            CFRelease(sysWide);
        }

        // Fallback: target SystemUIServer (always running) and read its role.
        // This requires accessibility permission but no focused app.
        NSArray *apps = [[NSWorkspace sharedWorkspace] runningApplications];
        for (NSRunningApplication *app in apps) {
            NSString *bid = [app bundleIdentifier];
            if (bid && [bid isEqualToString:@"com.apple.systemuiserver"]) {
                pid_t pid = [app processIdentifier];
                if (pid > 0) {
                    AXUIElementRef axApp = AXUIElementCreateApplication(pid);
                    if (axApp) {
                        CFTypeRef value = NULL;
                        AXError err = AXUIElementCopyAttributeValue(axApp, kAXRoleAttribute, &value);
                        if (value) CFRelease(value);
                        CFRelease(axApp);
                        if (err == kAXErrorSuccess) {
                            return 1;
                        }
                    }
                }
                break;
            }
        }

        // Last fallback: try any non-self running app.
        pid_t selfPid = [[NSProcessInfo processInfo] processIdentifier];
        for (NSRunningApplication *app in apps) {
            pid_t pid = [app processIdentifier];
            if (pid <= 0 || pid == selfPid) continue;
            AXUIElementRef axApp = AXUIElementCreateApplication(pid);
            if (axApp) {
                CFTypeRef value = NULL;
                AXError err = AXUIElementCopyAttributeValue(axApp, kAXRoleAttribute, &value);
                if (value) CFRelease(value);
                CFRelease(axApp);
                if (err == kAXErrorSuccess) {
                    return 1;
                }
                // If we get APIDisabled, accessibility is off; stop trying.
                if (err == kAXErrorAPIDisabled) {
                    return 0;
                }
            }
        }
        return 0;
    }
}

// Check TCC database for accessibility grant by bundle ID (requires Full
// Disk Access to read; returns 0 without it).
int teletype_tcc_db_accessibility_granted(void) {
    @autoreleasepool {
        NSString *query = @"SELECT auth_value FROM access WHERE service='kTCCServiceAccessibility' AND client='com.teletype.app';";
        NSTask *task = [[NSTask alloc] init];
        [task setLaunchPath:@"/usr/bin/sqlite3"];
        [task setArguments:@[@"/Library/Application Support/com.apple.TCC/TCC.db", query]];
        NSPipe *pipe = [NSPipe pipe];
        [task setStandardOutput:pipe];
        [task setStandardError:[NSPipe pipe]];

        @try {
            [task launch];
        } @catch (NSException *e) {
            return 0;
        }
        [task waitUntilExit];

        if (task.terminationStatus != 0) {
            return 0;
        }

        NSData *data = [pipe.fileHandleForReading readDataToEndOfFile];
        NSString *result = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
        return [result isEqualToString:@"2\n"] ? 1 : 0;
    }
}
