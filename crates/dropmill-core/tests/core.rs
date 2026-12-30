use dropmill_core::*;
use std::{fs, io::Write, path::PathBuf};
#[test]
fn import_sort_origin_and_rejections() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let a = dir.join("章节 2");
    let b = dir.join("章节 1");
    fs::create_dir_all(a.join("nested")).unwrap();
    fs::create_dir(&b).unwrap();
    for name in ["10.JPG", "1.jpg", "2.jpg", "ignore.txt", "nested/20.jpg"] {
        fs::write(a.join(name), []).unwrap();
    }
    fs::write(b.join("3.jpg"), []).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&a, a.join("nested/back")).unwrap();
    let mut inputs = Inputs::default();
    let c = Cancel::default();
    let notices = inputs
        .append(
            &[a.clone(), a.join("2.jpg"), a.join("missing")],
            &["jpg"],
            false,
            true,
            &c,
        )
        .unwrap();
    assert_eq!(notices.len(), 3);
    inputs
        .append(&[b, a.clone()], &["jpg"], true, true, &c)
        .unwrap();
    let names = || {
        inputs
            .files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(), ["1.jpg", "2.jpg", "10.JPG", "3.jpg", "20.jpg"]);
    inputs.sort(Sort::Name);
    assert!(inputs.files[2].path.ends_with("3.jpg"));
    inputs.files.reverse();
    inputs.retain(|f| !f.path.starts_with(&a));
    assert_eq!(
        Destination::default()
            .targets(&inputs, false, "pdf")
            .unwrap(),
        [a.join("章节 2.pdf")]
    );
    inputs.retain(|_| false);
    assert_eq!(inputs.origin, None);
}
#[test]
fn names_preserve_and_never_alias_sources() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let mut inputs = Inputs::default();
    for folder in ["a/shared", "b/shared"] {
        let p = root.join(folder);
        fs::create_dir_all(p.join("子 1")).unwrap();
        fs::write(p.join("子 1/movie.mp4"), []).unwrap();
        inputs
            .append(&[p], &["mp4"], true, false, &Cancel::default())
            .unwrap();
    }
    let mut out = Destination {
        dir: Some(root.join("out")),
        preserve: true,
        ..Default::default()
    };
    let paths = out.targets(&inputs, true, "mp4").unwrap();
    assert!(paths[0].ends_with("shared/子 1/movie.mp4"));
    assert!(paths[1].ends_with("shared (2)/子 1/movie.mp4"));
    assert!(!root.join("out").exists());
    out.preserve = false;
    let flat = preview(&out.targets(&inputs, true, "mp4").unwrap()).unwrap();
    assert!(flat[1].ends_with("movie (2).mp4"));
    out.dir = Some(root.join("a/shared/子 1"));
    assert!(out.targets(&inputs, true, "mp4").is_err());
    out.dir = None;
    out.suffix = Some(String::new());
    assert!(out.targets(&inputs, true, "mp4").is_err());
}
#[test]
fn reservations_renumber_on_external_race_and_clean_up() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.pdf");
    let reserve = || {
        Reservation::reserve(std::slice::from_ref(&path))
            .unwrap()
            .pop()
            .unwrap()
    };
    let mut first = reserve();
    let second = reserve();
    assert_ne!(first.path, second.path);
    let mut tmp = first.temporary().unwrap();
    tmp.write_all(b"own").unwrap();
    fs::write(&path, b"external").unwrap();
    let saved = first.commit(tmp, &Cancel::default()).unwrap();
    assert!(saved.ends_with("book (3).pdf"));
    assert_eq!(fs::read(&path).unwrap(), b"external");
    drop(second);
    let mut next = reserve();
    let mut t = next.temporary().unwrap();
    t.write_all(b"cancel").unwrap();
    let owned: PathBuf = t.path().into();
    let cancel = Cancel::default();
    cancel.stop();
    assert!(next.commit(t, &cancel).is_err());
    assert!(!owned.exists());
    assert!(!next.path.exists());
}

#[test]
fn cancelled_waiter_releases_its_queue_position() {
    let gate = Gate::new(1);
    let holder = Task::new(|_| {});
    let permit = gate.acquire(&holder, None).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let waiting = Task::new(move |e| {
        if matches!(e, Event::Phase(..)) {
            tx.send(()).unwrap();
        }
    });
    std::thread::scope(|scope| {
        let handle = scope.spawn(|| gate.acquire(&waiting, None).is_err());
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        waiting.cancel.stop();
        assert!(handle.join().unwrap());
    });
    drop(permit);
    assert!(gate.acquire(&holder, None).is_ok());
}
