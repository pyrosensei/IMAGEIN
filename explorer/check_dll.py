"""Load the built COM DLL in a private Python process. No registration or launch.

From the project root after building, run:
    python -B explorer/check_dll.py target/explorer/release/imagein_explorer.dll
"""
import ctypes as c
from pathlib import Path
import sys
import uuid

P, HR, U32 = c.c_void_p, c.c_long, c.c_uint32
GUID = c.c_ubyte * 16


def guid(value):
    return GUID.from_buffer_copy(uuid.UUID(value).bytes_le)


CLSID = guid("0844BFA5-E5BF-4643-A2C6-D2AE89F219D2")
FACTORY = guid("00000001-0000-0000-C000-000000000046")
COMMAND = guid("A08CE4D0-FA25-44AB-B57C-C7B1C323E0B9")


def method(obj, slot, *types, result=HR):
    table = c.cast(obj, c.POINTER(c.POINTER(P))).contents
    return c.WINFUNCTYPE(result, P, *types)(table[slot])


def check(hr):
    if hr != 0:
        raise RuntimeError(f"Unexpected HRESULT {hr & 0xffffffff:#010x}")


def verify(path):
    if not __debug__ or c.sizeof(P) != 8:
        raise RuntimeError("Use standard x64 Python without -O")
    ole = c.WinDLL("ole32")
    ole.CoTaskMemFree.argtypes = [P]
    ole.CoTaskMemFree.restype = None
    shell = c.WinDLL("shell32")
    shell.SHParseDisplayName.argtypes = [c.c_wchar_p, P, P, U32, P]
    shell.SHCreateShellItemArrayFromIDLists.argtypes = [U32, P, P]
    dll = c.WinDLL(str(path))
    dll.DllGetClassObject.argtypes = [P, P, P]
    factory, verb, item, items = P(), P(), P(), P()
    sample = Path(__file__).resolve().parents[1] / "docs" / "Field School.png"
    initialized = ole.CoInitializeEx(None, 2)
    if initialized < 0:
        check(initialized)
    try:
        check(dll.DllCanUnloadNow())
        check(dll.DllGetClassObject(c.byref(CLSID), c.byref(FACTORY), c.byref(factory)))
        check(method(factory, 3, P, P, P)(factory, None, c.byref(COMMAND), c.byref(verb)))
        assert dll.DllCanUnloadNow() == 1
        check(shell.SHParseDisplayName(str(sample), None, c.byref(item), 0, None))
        check(shell.SHCreateShellItemArrayFromIDLists(1, c.byref(item), c.byref(items)))
        for slot, expected in (
            (3, "Resize with IMAGEIN…"),
            (4, f'"{path.with_name("IMAGEIN.exe")}",0'),
        ):
            value = P()
            check(method(verb, slot, P, P)(verb, items, c.byref(value)))
            try:
                assert c.wstring_at(value) == expected
            finally:
                ole.CoTaskMemFree(value)
        state = U32(99)
        check(method(verb, 7, P, c.c_int, P)(verb, items, 0, c.byref(state)))
        assert state.value == 0
    finally:
        for obj in (items, verb, factory):
            if obj:
                method(obj, 2, result=U32)(obj)
        ole.CoTaskMemFree(item)
        ole.CoUninitialize()
    check(dll.DllCanUnloadNow())
    print("Loaded x64 DLL, verified factory, real selection, title, icon and unload eligibility.")


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve(strict=True))
