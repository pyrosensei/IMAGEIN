use super::*;
use std::sync::Mutex;
use windows_sys::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    UI::Shell::{SHCreateShellItemArrayFromIDLists, SHParseDisplayName},
};

static LAUNCHED: Mutex<Vec<OsString>> = Mutex::new(Vec::new());
pub(super) fn capture(cmd: &mut Command) {
    let mut args = LAUNCHED.lock().unwrap();
    args.push(cmd.get_program().to_owned());
    args.extend(cmd.get_args().map(OsStr::to_owned));
}

fn shell(paths: &[&Path]) -> OwnedItem {
    let mut ids = Vec::new();
    unsafe {
        for path in paths {
            let mut id = null_mut();
            assert_eq!(
                SHParseDisplayName(
                    wide(path.as_os_str()).as_ptr(),
                    null_mut(),
                    &mut id,
                    0,
                    null_mut()
                ),
                S_OK,
                "SHParseDisplayName({path:?})"
            );
            ids.push(id.cast_const());
        }
        let mut array = null_mut();
        let hr = SHCreateShellItemArrayFromIDLists(ids.len() as u32, ids.as_ptr(), &mut array);
        for id in ids {
            CoTaskMemFree(id.cast())
        }
        assert_eq!(hr, S_OK);
        assert!(!array.is_null());
        OwnedItem(array)
    }
}

#[test]
fn unicode_paths_are_one_argument_and_only_supported_suffixes_match() {
    let exe = Path::new(r"C:\Apps\My App\IMAGEIN.exe");
    for ext in ["JpG", "JPEG", "PNG", "webP"] {
        let path = PathBuf::from(format!(r"C:\Images\अभ्यास & (1) %PATH% # 🪴.{ext}"));
        assert!(eligible(&path));
        let cmd = launch_args(exe, &path);
        assert_eq!(cmd.get_program(), exe);
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                OsStr::new("--portable"),
                OsStr::new("--quick"),
                path.as_os_str()
            ]
        );
    }
    for bad in [
        "test.jpg",
        r"C:\test.jpg.txt",
        r"C:\test.bmp",
        r"C:\test",
        r"C:\test.png.lnk",
    ] {
        assert!(!eligible(Path::new(bad)));
    }
}

#[test]
fn factory_real_shell_arrays_and_unload() {
    // Shell parsing expects an ordinary Windows path. Cargo can supply a
    // verbatim path, where forward slashes are not directory separators.
    let dir = env!("CARGO_MANIFEST_DIR");
    let root = Path::new(dir.strip_prefix(r"\\?\").unwrap_or(dir))
        .parent()
        .unwrap();
    let pass = root.join("docs").join("Field School.png");
    let other = root
        .join("docs")
        .join("media")
        .join("field-school-35kb.webp");
    let text = root.join("README.md");
    unsafe {
        assert!(CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) >= 0);
        assert_eq!(DllCanUnloadNow(), S_OK);
        let mut factory = null_mut();
        assert_eq!(
            DllGetClassObject(&FACTORY, &FACTORY, &mut factory),
            CLASS_E_CLASSNOTAVAILABLE
        );
        assert_eq!(
            DllGetClassObject(&CLSID, &COMMAND, &mut factory),
            E_NOINTERFACE
        );
        assert_eq!(DllCanUnloadNow(), S_OK);
        assert_eq!(DllGetClassObject(&CLSID, &FACTORY, &mut factory), S_OK);
        assert_eq!(DllCanUnloadNow(), S_FALSE);
        let table = &**factory.cast::<*const FactoryTable>();
        let mut command = null_mut();
        assert_eq!((table.lock)(factory, 1), S_OK);
        assert_eq!(
            (table.create)(factory, factory, &COMMAND, &mut command),
            CLASS_E_NOAGGREGATION
        );
        assert_eq!(
            (table.create)(factory, null_mut(), &FACTORY, &mut command),
            E_NOINTERFACE
        );
        assert_eq!(
            (table.create)(factory, null_mut(), &COMMAND, &mut command),
            S_OK
        );
        assert_eq!((table.lock)(factory, 0), S_OK);
        assert_eq!((table.base.Release)(factory), 0);
        assert_eq!(DllCanUnloadNow(), S_FALSE);
        let verb = &**command.cast::<*const CommandTable>();
        let mut unknown = null_mut();
        assert_eq!(
            (verb.base.QueryInterface)(command, &IID_IUnknown, &mut unknown),
            S_OK
        );
        assert_eq!(unknown, command);
        assert_eq!((verb.base.Release)(unknown), 1);
        let mut canon = GUID::default();
        assert_eq!((verb.canonical)(command, &mut canon), S_OK);
        assert!(equal(&canon, &CLSID));
        let mut state = -1;
        assert_eq!((verb.state)(command, null_mut(), 0, &mut state), S_OK);
        assert_eq!(state, ECS_HIDDEN);
        assert_eq!((verb.state)(command, null_mut(), 0, null_mut()), E_POINTER);
        let exe = std::env::current_exe()
            .unwrap()
            .with_file_name("IMAGEIN.exe");
        let mut value = null_mut();
        assert_eq!((verb.title)(command, null_mut(), &mut value), S_OK);
        assert_eq!(take_name(value).unwrap(), TITLE);
        assert_eq!((verb.icon)(command, null_mut(), &mut value), S_OK);
        assert_eq!(
            take_name(value).unwrap(),
            OsString::from(format!("\"{}\",0", exe.display()))
        );
        for array in [shell(&[root]), shell(&[&text]), shell(&[&pass, &other])] {
            assert_eq!((verb.state)(command, array.0, 0, &mut state), S_OK);
            assert_eq!(state, ECS_HIDDEN);
            assert_eq!((verb.invoke)(command, array.0, null_mut()), E_INVALIDARG);
        }
        assert!(LAUNCHED.lock().unwrap().is_empty());
        for path in [pass, other] {
            let array = shell(&[&path]);
            assert_eq!((verb.state)(command, array.0, 0, &mut state), S_OK);
            assert_eq!(state, ECS_ENABLED);
            assert_eq!((verb.invoke)(command, array.0, null_mut()), S_OK);
            let args = std::mem::take(&mut *LAUNCHED.lock().unwrap());
            assert_eq!(
                args,
                [
                    exe.as_os_str(),
                    OsStr::new("--portable"),
                    OsStr::new("--quick"),
                    path.as_os_str()
                ]
            );
        }
        assert_eq!((verb.base.Release)(command), 0);
        assert_eq!(DllCanUnloadNow(), S_OK);
        CoUninitialize();
    }
}
