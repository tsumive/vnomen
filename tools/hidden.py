"""Run a check that opens windows without showing them (Windows).

A check calls `hidden.rerun()` first: it starts itself again on a desktop of its
own that is never shown, so no window comes up in front of the user, and the
user's mouse and keyboard do not reach the app under test. Its programs start on
the same desktop, with a settings folder of their own, so that crash reports and
kept worksheets of a check do not turn up in the user's vNomen. `VNOMEN_SHOW=1` shows the windows after all. On other systems
nothing changes; there, `xvfb-run` does the same.
"""

import ctypes
import os
import sys
import tempfile
from pathlib import Path


def rerun():
    if os.name != "nt" or os.environ.get("VNOMEN_SHOW") or os.environ.get("CHECK_IS_HIDDEN"):
        return
    from ctypes import wintypes as w

    class StartupInfo(ctypes.Structure):
        _fields_ = [
            ("cb", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR),
            ("x", w.DWORD), ("y", w.DWORD), ("xs", w.DWORD), ("ys", w.DWORD),
            ("xc", w.DWORD), ("yc", w.DWORD), ("fill", w.DWORD), ("flags", w.DWORD),
            ("show", w.WORD), ("cb2", w.WORD), ("reserved2", ctypes.c_void_p),
            ("stdin", w.HANDLE), ("stdout", w.HANDLE), ("stderr", w.HANDLE),
        ]  # fmt: skip

    class ProcessInfo(ctypes.Structure):
        _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]

    import msvcrt
    import subprocess

    user = ctypes.WinDLL("user32", use_last_error=True)
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    user.CreateDesktopW.restype = w.HANDLE
    user.CreateDesktopW.argtypes = [w.LPCWSTR, w.LPCWSTR, ctypes.c_void_p, w.DWORD, w.DWORD, ctypes.c_void_p]
    kernel.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
    kernel.GetExitCodeProcess.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]
    kernel.TerminateProcess.argtypes = [w.HANDLE, w.UINT]
    name = f"vnomen-check-{os.getpid()}"
    GENERIC_ALL = 0x10000000
    if not user.CreateDesktopW(name, None, None, 0, GENERIC_ALL, None):
        sys.exit(f"no hidden desktop (error {ctypes.get_last_error()}); VNOMEN_SHOW=1 shows the windows")
    info = StartupInfo(cb=ctypes.sizeof(StartupInfo), desktop=name, flags=0x100)
    sys.stdout.flush()
    for field, stream in (("stdout", sys.stdout), ("stderr", sys.stderr)):
        handle = msvcrt.get_osfhandle(stream.fileno())
        os.set_handle_inheritable(handle, True)
        setattr(info, field, handle)
    os.environ["CHECK_IS_HIDDEN"] = "1"
    settings = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
    os.environ["APPDATA"] = settings.name
    line = ctypes.create_unicode_buffer(subprocess.list2cmdline([sys.executable, *sys.argv]))
    made = ProcessInfo()
    if not kernel.CreateProcessW(None, line, None, None, True, 0, None, None, ctypes.byref(info), ctypes.byref(made)):
        sys.exit(f"cannot start on the hidden desktop (error {ctypes.get_last_error()})")
    try:
        while kernel.WaitForSingleObject(made.process, 200):
            pass
    except KeyboardInterrupt:
        kernel.TerminateProcess(made.process, 1)
        raise
    code = w.DWORD()
    kernel.GetExitCodeProcess(made.process, ctypes.byref(code))
    for report in Path(settings.name).glob("vNomen/crashes/crash*.txt"):
        print(report.read_text(encoding="utf-8").split("backtrace:")[0], file=sys.stderr)
    sys.exit(code.value)
