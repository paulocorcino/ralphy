// Throwaway keychain probe for the at-rest secret spike. Not product code.
// usage: probe <keychain-path> <add|read|add-dp|read-dp> <account>
#include <Security/Security.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#ifndef PROBE_VERSION
#define PROBE_VERSION "v1"
#endif

static void on_alarm(int s) {
  (void)s;
  printf("%s BLOCKED (no answer in 15 s)\n", PROBE_VERSION);
  fflush(stdout);
  _exit(3);
}

static void report(const char *what, OSStatus st) {
  CFStringRef m = SecCopyErrorMessageString(st, NULL);
  char buf[256] = "";
  if (m) {
    CFStringGetCString(m, buf, sizeof buf, kCFStringEncodingUTF8);
    CFRelease(m);
  }
  printf("%s %s: %d (%s)\n", PROBE_VERSION, what, (int)st, buf);
}

int main(int argc, char **argv) {
  if (argc < 4) {
    fprintf(stderr, "usage: probe <keychain> <op> <account>\n");
    return 2;
  }
  signal(SIGALRM, on_alarm);
  alarm(15);
  SecKeychainSetUserInteractionAllowed(false);
  const char *op = argv[2];
  int dp = strstr(op, "-dp") != NULL;
  CFStringRef account = CFStringCreateWithCString(NULL, argv[3], kCFStringEncodingUTF8);
  SecKeychainRef kc = NULL;
  if (!dp) {
    OSStatus st = SecKeychainOpen(argv[1], &kc);
    if (st) { report("open", st); return 1; }
  }
  CFMutableDictionaryRef q = CFDictionaryCreateMutable(
      NULL, 0, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
  CFDictionarySetValue(q, kSecClass, kSecClassGenericPassword);
  CFDictionarySetValue(q, kSecAttrService, CFSTR("dev.ralphy.spike"));
  CFDictionarySetValue(q, kSecAttrAccount, account);
  CFDictionarySetValue(q, kSecUseAuthenticationUI, kSecUseAuthenticationUIFail);
  if (dp) CFDictionarySetValue(q, kSecUseDataProtectionKeychain, kCFBooleanTrue);
  if (!strcmp(op, "delete")) {
    CFArrayRef l = CFArrayCreate(NULL, (const void **)&kc, 1, &kCFTypeArrayCallBacks);
    CFDictionarySetValue(q, kSecMatchSearchList, l);
    CFDictionarySetValue(q, kSecMatchLimit, kSecMatchLimitOne);
    report(op, SecItemDelete(q));
    return 0;
  }
  if (!strncmp(op, "add", 3)) {
    CFDataRef data = CFDataCreate(NULL, (const UInt8 *)"secret-value", 12);
    CFDictionarySetValue(q, kSecValueData, data);
    if (!dp) CFDictionarySetValue(q, kSecUseKeychain, kc);
    if (!strcmp(op, "add-any")) {
      SecAccessRef access = NULL;
      CFArrayRef none = CFArrayCreate(NULL, NULL, 0, &kCFTypeArrayCallBacks);
      report("access-create", SecAccessCreate(CFSTR("dev.ralphy.spike"), none, &access));
      CFArrayRef acls = SecAccessCopyMatchingACLList(access, kSecACLAuthorizationDecrypt);
      for (CFIndex i = 0; acls && i < CFArrayGetCount(acls); i++) {
        SecACLRef acl = (SecACLRef)CFArrayGetValueAtIndex(acls, i);
        report("acl-any", SecACLSetContents(acl, NULL, CFSTR("dev.ralphy.spike"), 0));
      }
      CFDictionarySetValue(q, kSecAttrAccess, access);
    }
    report(op, SecItemAdd(q, NULL));
  } else {
    if (!dp) {
      CFArrayRef list = CFArrayCreate(NULL, (const void **)&kc, 1, &kCFTypeArrayCallBacks);
      CFDictionarySetValue(q, kSecMatchSearchList, list);
    }
    CFDictionarySetValue(q, kSecReturnData, kCFBooleanTrue);
    CFTypeRef out = NULL;
    OSStatus st = SecItemCopyMatching(q, &out);
    report(op, st);
    if (!st && out) printf("  value length %ld\n", (long)CFDataGetLength(out));
  }
  return 0;
}
