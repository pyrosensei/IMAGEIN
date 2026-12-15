//! Single-verb COM server. No registration, settings, or pixel processing.
//! ABI layouts follow objidl.h and shobjidl.h. Each COM pointer embeds the
//! address of its vtable at offset zero. Interface methods assume the caller
//! owns a reference throughout the call and supplies valid non-null pointers
//! or null for optional inputs. COM owns strings returned by SHStrDupW.
use std::{
    ffi::{OsStr, OsString, c_void},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    process::Command,
    ptr::{addr_of, null_mut},
    sync::atomic::{AtomicU32, Ordering::SeqCst},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{Com::CoTaskMemFree, LibraryLoader::*},
        UI::Shell::{ECF_DEFAULT, ECS_ENABLED, ECS_HIDDEN, SHStrDupW, SIGDN_FILESYSPATH},
    },
    core::{GUID, HRESULT, IID_IUnknown, IUnknown_Vtbl},
};

#[cfg(test)]
mod tests;

const CLSID: GUID = GUID::from_u128(0x0844bfa5_e5bf_4643_a2c6_d2ae89f219d2);
const FACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
const COMMAND: GUID = GUID::from_u128(0xa08ce4d0_fa25_44ab_b57c_c7b1c323e0b9);
const TITLE: &str = "Resize with IMAGEIN…";
type Ptr = *mut c_void;
type StringMethod = unsafe extern "system" fn(Ptr, Ptr, *mut *mut u16) -> HRESULT;

#[repr(C)]
struct FactoryTable {
    base: IUnknown_Vtbl,
    create: unsafe extern "system" fn(Ptr, Ptr, *const GUID, *mut Ptr) -> HRESULT,
    lock: unsafe extern "system" fn(Ptr, i32) -> HRESULT,
}
#[repr(C)]
struct CommandTable {
    base: IUnknown_Vtbl,
    title: StringMethod,
    icon: StringMethod,
    tooltip: StringMethod,
    canonical: unsafe extern "system" fn(Ptr, *mut GUID) -> HRESULT,
    state: unsafe extern "system" fn(Ptr, Ptr, i32, *mut i32) -> HRESULT,
    invoke: unsafe extern "system" fn(Ptr, Ptr, Ptr) -> HRESULT,
    flags: unsafe extern "system" fn(Ptr, *mut i32) -> HRESULT,
    children: unsafe extern "system" fn(Ptr, *mut Ptr) -> HRESULT,
}
const UNKNOWN: IUnknown_Vtbl = IUnknown_Vtbl {
    QueryInterface: query,
    AddRef: add_ref,
    Release: release,
};
static FACTORY_TABLE: FactoryTable = FactoryTable {
    base: UNKNOWN,
    create,
    lock,
};
static COMMAND_TABLE: CommandTable = CommandTable {
    base: UNKNOWN,
    title,
    icon,
    tooltip,
    canonical,
    state,
    invoke,
    flags,
    children,
};

#[repr(C)]
struct Object {
    table: *const IUnknown_Vtbl,
    iid: GUID,
    refs: AtomicU32,
}
static OBJECTS: AtomicU32 = AtomicU32::new(0);
static LOCKS: AtomicU32 = AtomicU32::new(0);

fn equal(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe extern "system" fn add_ref(this: Ptr) -> u32 {
    // A live reference guarantees the allocation is still present.
    unsafe { (*this.cast::<Object>()).refs.fetch_add(1, SeqCst) + 1 }
}
unsafe extern "system" fn release(this: Ptr) -> u32 {
    let ptr = this.cast::<Object>();
    let refs = unsafe { (*ptr).refs.fetch_sub(1, SeqCst) } - 1;
    if refs == 0 {
        // Exactly the last Release consumes the Box returned by construct.
        unsafe { drop(Box::from_raw(ptr)) };
        OBJECTS.fetch_sub(1, SeqCst);
    }
    refs
}
unsafe extern "system" fn query(this: Ptr, id: *const GUID, out: *mut Ptr) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { out.write(null_mut()) };
    let Some(id) = (unsafe { id.as_ref() }) else {
        return E_POINTER;
    };
    if !equal(id, &IID_IUnknown) && !equal(id, unsafe { &(*this.cast::<Object>()).iid }) {
        return E_NOINTERFACE;
    }
    unsafe {
        add_ref(this);
        out.write(this)
    };
    S_OK
}
unsafe fn construct(
    table: &'static IUnknown_Vtbl,
    iid: GUID,
    id: *const GUID,
    out: *mut Ptr,
) -> HRESULT {
    OBJECTS.fetch_add(1, SeqCst);
    let this = Box::into_raw(Box::new(Object {
        table,
        iid,
        refs: AtomicU32::new(1),
    }))
    .cast();
    unsafe {
        let result = query(this, id, out);
        release(this);
        result
    }
}
unsafe extern "system" fn create(_: Ptr, outer: Ptr, id: *const GUID, out: *mut Ptr) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { out.write(null_mut()) };
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    unsafe { construct(&COMMAND_TABLE.base, COMMAND, id, out) }
}
unsafe extern "system" fn lock(_: Ptr, yes: i32) -> HRESULT {
    if yes != 0 {
        LOCKS.fetch_add(1, SeqCst);
    } else if LOCKS
        .try_update(SeqCst, SeqCst, |v| v.checked_sub(1))
        .is_err()
    {
        return E_UNEXPECTED;
    }
    S_OK
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    id: *const GUID,
    out: *mut Ptr,
) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { out.write(null_mut()) };
    let Some(class) = (unsafe { class.as_ref() }) else {
        return E_POINTER;
    };
    if !equal(class, &CLSID) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    unsafe { construct(&FACTORY_TABLE.base, FACTORY, id, out) }
}
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(SeqCst) == 0 && LOCKS.load(SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}
unsafe fn duplicate(s: &OsStr, out: *mut *mut u16) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe {
        out.write(null_mut());
        SHStrDupW(wide(s).as_ptr(), out)
    }
}

fn application() -> Result<PathBuf, HRESULT> {
    let mut module = null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // The command holds this module live. Resolve the DLL itself, never
    // Explorer's EXE, current directory, file association, or PATH.
    if unsafe { GetModuleHandleExW(flags, addr_of!(COMMAND_TABLE).cast(), &mut module) } == 0 {
        return Err(E_FAIL);
    }
    let mut buffer = vec![0u16; 32768];
    let n =
        unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if n == 0 || n >= buffer.len() {
        return Err(E_FAIL);
    }
    let path = PathBuf::from(OsString::from_wide(&buffer[..n]));
    if !path.is_absolute() {
        return Err(E_FAIL);
    }
    Ok(path.with_file_name("IMAGEIN.exe"))
}
unsafe extern "system" fn title(_: Ptr, _: Ptr, out: *mut *mut u16) -> HRESULT {
    unsafe { duplicate(OsStr::new(TITLE), out) }
}
unsafe extern "system" fn tooltip(_: Ptr, _: Ptr, out: *mut *mut u16) -> HRESULT {
    unsafe { duplicate(OsStr::new("Resize and compress images for upload"), out) }
}
unsafe extern "system" fn icon(_: Ptr, _: Ptr, out: *mut *mut u16) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { out.write(null_mut()) };
    let Ok(path) = application() else {
        return E_FAIL;
    };
    let mut spec = OsString::from("\"");
    spec.push(path);
    spec.push("\",0");
    unsafe { duplicate(&spec, out) }
}
unsafe extern "system" fn canonical(_: Ptr, out: *mut GUID) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { out.write(CLSID) };
    S_OK
}
unsafe extern "system" fn flags(_: Ptr, out: *mut i32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { out.write(ECF_DEFAULT) };
    S_OK
}
unsafe extern "system" fn children(_: Ptr, out: *mut Ptr) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { out.write(null_mut()) };
    E_NOTIMPL
}

// Prefixes of IShellItemArray and IShellItem. Skip unused slots, never
// dereference them. The caller retains the array. We own item 0 and its name.
#[repr(C)]
struct ArrayTable {
    base: IUnknown_Vtbl,
    unused: [usize; 4],
    count: unsafe extern "system" fn(Ptr, *mut u32) -> HRESULT,
    item: unsafe extern "system" fn(Ptr, u32, *mut Ptr) -> HRESULT,
}
#[repr(C)]
struct ItemTable {
    base: IUnknown_Vtbl,
    unused: [usize; 2],
    name: unsafe extern "system" fn(Ptr, i32, *mut *mut u16) -> HRESULT,
    attributes: unsafe extern "system" fn(Ptr, u32, *mut u32) -> HRESULT,
}
struct OwnedItem(Ptr);
impl Drop for OwnedItem {
    fn drop(&mut self) {
        unsafe {
            ((**self.0.cast::<*const IUnknown_Vtbl>()).Release)(self.0);
        }
    }
}
unsafe fn take_name(raw: *mut u16) -> Option<OsString> {
    if raw.is_null() {
        return None;
    }
    // The shell returns a NUL-terminated, task-allocated Unicode string.
    unsafe {
        let n = (0..32768).find(|&i| *raw.add(i) == 0);
        let value = n.map(|len| OsString::from_wide(std::slice::from_raw_parts(raw, len)));
        CoTaskMemFree(raw.cast());
        value
    }
}
fn eligible(path: &Path) -> bool {
    path.is_absolute()
        && path.extension().is_some_and(|ext| {
            ["jpg", "jpeg", "png", "webp"]
                .iter()
                .any(|s| ext.eq_ignore_ascii_case(s))
        })
}
unsafe fn selection(array: Ptr) -> Option<PathBuf> {
    if array.is_null() {
        return None;
    }
    const SFGAO_FOLDER: u32 = 0x20000000;
    const SFGAO_FILESYSTEM: u32 = 0x40000000;
    // Only shell metadata is needed here. Do not open or decode the picture.
    unsafe {
        let items = &**array.cast::<*const ArrayTable>();
        let mut count = 0;
        if (items.count)(array, &mut count) < 0 || count != 1 {
            return None;
        }
        let mut raw = null_mut();
        if (items.item)(array, 0, &mut raw) < 0 || raw.is_null() {
            return None;
        }
        let item = OwnedItem(raw);
        let table = &**item.0.cast::<*const ItemTable>();
        let mut attrs = 0;
        let mask = SFGAO_FOLDER | SFGAO_FILESYSTEM;
        // S_FALSE is a successful partial match for an ordinary file.
        if (table.attributes)(item.0, mask, &mut attrs) < 0 || attrs & mask != SFGAO_FILESYSTEM {
            return None;
        }
        let mut name = null_mut();
        if (table.name)(item.0, SIGDN_FILESYSPATH, &mut name) < 0 {
            return None;
        }
        let path = PathBuf::from(take_name(name)?);
        eligible(&path).then_some(path)
    }
}
unsafe extern "system" fn state(_: Ptr, array: Ptr, _: i32, out: *mut i32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let enabled = unsafe { selection(array) }.is_some();
    unsafe { out.write(if enabled { ECS_ENABLED } else { ECS_HIDDEN }) };
    S_OK
}
fn launch_args(exe: &Path, path: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.arg("--portable").arg("--quick").arg(path);
    cmd
}
unsafe extern "system" fn invoke(_: Ptr, array: Ptr, _: Ptr) -> HRESULT {
    let Some(path) = (unsafe { selection(array) }) else {
        return E_INVALIDARG;
    };
    let Ok(exe) = application() else {
        return E_FAIL;
    };
    // No shell, string interpolation or path lookup. Pass exactly one path.
    let mut cmd = launch_args(&exe, &path);
    #[cfg(not(test))]
    {
        match cmd.spawn() {
            Ok(_) => S_OK,
            Err(e) => e
                .raw_os_error()
                .filter(|&n| n > 0)
                .map_or(E_FAIL, |n| 0x80070000u32 as i32 | (n & 0xffff)),
        }
    }
    #[cfg(test)]
    {
        tests::capture(&mut cmd);
        S_OK
    }
}
