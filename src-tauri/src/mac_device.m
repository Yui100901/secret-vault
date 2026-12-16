// Touch ID protects a random, device-specific credential. The password and
// account data never enter this code. All Keychain calls run on a worker.
#import <Foundation/Foundation.h>
#import <LocalAuthentication/LocalAuthentication.h>
#import <Security/Security.h>
#import <os/lock.h>
#import <dispatch/dispatch.h>

// Keep these values in sync with mac_device.rs. Never return system diagnostics.
enum { SV_OK = 0, SV_UNSUPPORTED, SV_NOT_ENROLLED, SV_UNAVAILABLE, SV_CANCELLED, SV_DENIED, SV_BLOCKED };
enum { SV_SECRET_SIZE = 64 };

static NSMutableDictionary *item(const char *identifier) {
    // Biometrics require the data protection Keychain, including on macOS.
    // Do not silently fall back to a file-based Keychain or a syncable item.
    return [@{
        (__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
        (__bridge id)kSecAttrService: @"com.yui100901.secretvault.touch-id.v1",
        (__bridge id)kSecAttrAccount: [NSString stringWithUTF8String:identifier],
        (__bridge id)kSecUseDataProtectionKeychain: @YES,
        (__bridge id)kSecAttrSynchronizable: @NO
    } mutableCopy];
}

static int readiness(LAContext *context) {
    NSError *error = nil;
    if ([context canEvaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics error:&error]) {
        return context.biometryType == LABiometryTypeTouchID ? SV_OK : SV_UNSUPPORTED;
    }
    if (![error.domain isEqualToString:LAErrorDomain]) return SV_UNAVAILABLE;
    switch (error.code) {
        case LAErrorBiometryNotEnrolled: return SV_NOT_ENROLLED;
        case LAErrorBiometryNotAvailable: return SV_UNSUPPORTED;
        case LAErrorBiometryLockout: return SV_BLOCKED;
        default: return SV_UNAVAILABLE;
    }
}

int sv_mac_device_status(void) {
    @autoreleasepool {
        LAContext *context = [LAContext new];
        int state = readiness(context);
        if (state != SV_OK) return state;
        // A Mac may support Touch ID while the application has no authorized
        // access group. Probe a reserved, non-binding ID without reading data.
        context.interactionNotAllowed = YES;
        NSMutableDictionary *query = item("availability-probe");
        query[(__bridge id)kSecUseAuthenticationContext] = context;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)query, NULL);
        if (status == errSecMissingEntitlement) return SV_UNSUPPORTED;
        return (status == errSecItemNotFound || status == errSecSuccess) ? SV_OK : SV_UNAVAILABLE;
    }
}

int sv_mac_device_add(const char *identifier, const uint8_t *bytes) {
    @autoreleasepool {
        int state = readiness([LAContext new]);
        if (state != SV_OK) return state;
        SecAccessControlRef acl = SecAccessControlCreateWithFlags(
            NULL, kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            kSecAccessControlBiometryCurrentSet, NULL);
        if (!acl) return SV_UNAVAILABLE;
        NSMutableDictionary *query = item(identifier);
        query[(__bridge id)kSecAttrAccessControl] = CFBridgingRelease(acl);
        query[(__bridge id)kSecValueData] = [NSData dataWithBytesNoCopy:(void *)bytes
                                                              length:SV_SECRET_SIZE
                                                        freeWhenDone:NO];
        // Never update an existing item. The caller must verify a new binding
        // with a separate read before committing its identifier to SQLite.
        OSStatus status = SecItemAdd((__bridge CFDictionaryRef)query, NULL);
        return status == errSecSuccess ? SV_OK : SV_UNAVAILABLE;
    }
}

static os_unfair_lock promptLock = OS_UNFAIR_LOCK_INIT;
static LAContext *currentPrompt;

// Lock events and the timeout can revoke the context without waiting behind
// a blocking Keychain read. A late timeout never invalidates the next prompt.
static BOOL retire(LAContext *context) {
    os_unfair_lock_lock(&promptLock);
    BOOL current = currentPrompt == context;
    if (current) currentPrompt = nil;
    os_unfair_lock_unlock(&promptLock);
    if (current) [context invalidate];
    return current;
}

void sv_mac_device_cancel(void) {
    @autoreleasepool {
        os_unfair_lock_lock(&promptLock);
        LAContext *context = currentPrompt;
        os_unfair_lock_unlock(&promptLock);
        if (context) retire(context);
    }
}

int sv_mac_device_read(const char *identifier, uint8_t *output) {
    @autoreleasepool {
        LAContext *context = [LAContext new];
        int state = readiness(context);
        if (state != SV_OK) return state;
        context.localizedFallbackTitle = @"";
        context.localizedReason = [NSLocale.preferredLanguages.firstObject hasPrefix:@"zh"]
            ? @"使用触控 ID 解锁密码本" : @"Unlock Secret Vault with Touch ID";
        context.touchIDAuthenticationAllowableReuseDuration = 0;
        os_unfair_lock_lock(&promptLock);
        BOOL occupied = currentPrompt != nil;
        if (!occupied) currentPrompt = context;
        os_unfair_lock_unlock(&promptLock);
        if (occupied) return SV_CANCELLED;

        __weak LAContext *pending = context;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC),
                       dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{
            LAContext *expired = pending;
            if (expired) retire(expired);
        });

        // Authentication is enforced by the Keychain ACL itself, with a fresh
        // context for every read. A successful policy check alone is never enough.
        NSMutableDictionary *query = item(identifier);
        query[(__bridge id)kSecUseAuthenticationContext] = context;
        query[(__bridge id)kSecReturnData] = @YES;
        CFTypeRef result = NULL;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)query, &result);
        NSData *data = CFBridgingRelease(result);
        if (!retire(context)) return SV_CANCELLED;
        if (status != errSecSuccess) {
            if (readiness([LAContext new]) == SV_BLOCKED) return SV_BLOCKED;
            if (status == errSecUserCanceled) return SV_CANCELLED;
            if (status == errSecAuthFailed) return SV_DENIED;
            if (status == errSecItemNotFound || status == errSecMissingEntitlement)
                return SV_UNSUPPORTED;
            return SV_UNAVAILABLE;
        }
        if (![data isKindOfClass:NSData.class] || data.length != SV_SECRET_SIZE) return SV_UNAVAILABLE;
        [data getBytes:output length:SV_SECRET_SIZE];
        return SV_OK;
    }
}

void sv_mac_device_delete(const char *identifier) {
    @autoreleasepool {
        LAContext *context = [LAContext new];
        context.interactionNotAllowed = YES;
        NSMutableDictionary *query = item(identifier);
        query[(__bridge id)kSecUseAuthenticationContext] = context;
        SecItemDelete((__bridge CFDictionaryRef)query);
    }
}
