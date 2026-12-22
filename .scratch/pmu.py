# Does this machine count instructions? perf_event_open(PERF_TYPE_HARDWARE, INSTRUCTIONS).
import ctypes, os, struct
libc = ctypes.CDLL(None, use_errno=True)
attr = bytearray(128); struct.pack_into("IIQ", attr, 0, 0, 128, 1); struct.pack_into("Q", attr, 40, 1 << 5 | 1 << 6)
fd = libc.syscall(298, (ctypes.c_char * 128).from_buffer(attr), 0, -1, -1, 0)
print("PMU fd", fd, os.strerror(ctypes.get_errno()) if fd < 0 else "")
if fd >= 0: sum(range(10**6)); print("PMU instructions", struct.unpack("Q", os.read(fd, 8))[0])
