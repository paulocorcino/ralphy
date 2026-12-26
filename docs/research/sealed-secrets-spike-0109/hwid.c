// Throwaway probe of the hardware ids of a Mac. Not product code.
// Prints a hash of each id. With "names" it prints the ids themselves, for a script that
// counts the files that name them: keep that output off a log.
#include <CommonCrypto/CommonDigest.h>
#include <IOKit/IOKitLib.h>
#include <CoreFoundation/CoreFoundation.h>
#include <Security/Security.h>
#include <mach/mach_time.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <uuid/uuid.h>
static void h(const char *n, const char *v) {
  unsigned char d[32]; CC_SHA256(v, (CC_LONG)strlen(v), d);
  printf("%s len=%zu hash=%02x%02x%02x%02x\n", n, strlen(v), d[0], d[1], d[2], d[3]);
}
static int get(CFStringRef k, char *b, int n) {
  io_service_t s = IOServiceGetMatchingService(0, IOServiceMatching("IOPlatformExpertDevice"));
  if (!s) return 0;
  CFTypeRef v = IORegistryEntryCreateCFProperty(s, k, NULL, 0); IOObjectRelease(s);
  int ok = v && CFGetTypeID(v) == CFStringGetTypeID() && CFStringGetCString(v, b, n, kCFStringEncodingUTF8);
  if (v) CFRelease(v); return ok;
}
int main(int c, char **a) {
  char u[128] = "", s[128] = "", g[40] = ""; uuid_t id; struct timespec w = {5, 0}, t0, t1;
  clock_gettime(CLOCK_MONOTONIC, &t0);
  int ok = get(CFSTR("IOPlatformUUID"), u, sizeof u);
  clock_gettime(CLOCK_MONOTONIC, &t1);
  if (c > 1) { printf("%s\n%s\n", u, (get(CFSTR("IOPlatformSerialNumber"), s, sizeof s), s)); return 0; }
  printf("uid=%d ok=%d us=%ld\n", getuid(), ok, (t1.tv_nsec - t0.tv_nsec) / 1000 + (t1.tv_sec - t0.tv_sec) * 1000000);
  h("IOPlatformUUID", u);
  int r = gethostuuid(id, &w); uuid_unparse_upper(id, g); printf("gethostuuid=%d same=%d\n", r, !strcmp(g, u));
  if (get(CFSTR("IOPlatformSerialNumber"), s, sizeof s)) h("serial", s); else puts("serial: none");
  const void *k[] = {kSecAttrKeyType, kSecAttrKeySizeInBits, kSecAttrTokenID}; int bits = 256;
  CFNumberRef b = CFNumberCreate(0, kCFNumberIntType, &bits);
  const void *v[] = {kSecAttrKeyTypeECSECPrimeRandom, b, kSecAttrTokenIDSecureEnclave};
  CFDictionaryRef p = CFDictionaryCreate(0, k, v, 3, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
  CFErrorRef e = NULL; SecKeyRef key = SecKeyCreateRandomKey(p, &e);
  printf("secure enclave key: %s code=%ld\n", key ? "made" : "refused", e ? (long)CFErrorGetCode(e) : 0);
  return 0;
}
