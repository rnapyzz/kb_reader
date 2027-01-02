//! Markdown ではない資料（PDF、PowerPoint、Word、Excel）。
//! 中身は読まず、左の一覧とリンクから、パソコンのいつものアプリで開くだけ

use std::path::{Component, Path, PathBuf};

/// 扱うのはこの4つだけ。プログラムや、マクロの入る形（.pptm など）は、うっかり動かさないように出さない
const KINDS: [&str; 4] = ["pdf", "pptx", "docx", "xlsx"];

pub fn is_paper(path: &Path) -> bool {
    let kind = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    // `~$資料.pptx` は、Office が開いているあいだだけ作る控え
    let temporary = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("~$"));
    !temporary && kind.is_some_and(|kind| KINDS.contains(&kind.as_str()))
}

/// 開いてよいか。シンボリックリンクの先まで見て、root の中の資料だけ
pub fn can_open(path: &Path, root: &Path) -> bool {
    match (path.canonicalize(), root.canonicalize()) {
        (Ok(path), Ok(root)) => path.starts_with(root) && path.is_file() && is_paper(&path),
        _ => false,
    }
}

/// リンクに書いてある資料を、一覧にある資料（papers）から探す。探し方はページのリンクと同じで、
/// 今のページ（page）から見た場所が先、なければ、パスの後ろが合うもののうち浅いほう
pub fn find(target: &str, page: Option<&Path>, root: &Path, papers: &[PathBuf]) -> Option<PathBuf> {
    if !is_paper(Path::new(target)) {
        return None;
    }
    let beside = page
        .and_then(|page| page.parent())
        .and_then(|dir| walk(dir, target))
        .filter(|path| papers.contains(path));
    let suffix = format!("/{target}");
    beside.or_else(|| {
        papers
            .iter()
            .filter(|path| {
                let path = path.strip_prefix(root).unwrap_or(path);
                let path = path.to_string_lossy().replace('\\', "/");
                path == target || path.ends_with(&suffix)
            })
            .min_by_key(|path| path.components().count())
            .cloned()
    })
}

/// dir から target へ進んだ場所。ファイルには触らず、文字の上だけで計算する
fn walk(dir: &Path, target: &str) -> Option<PathBuf> {
    let mut path = dir.to_path_buf();
    for part in Path::new(target).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                path.pop();
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 資料だけを見分ける() {
        for name in ["a.pdf", "b.PPTX", "c.docx", "d.xlsx"] {
            assert!(is_paper(Path::new(name)), "{name}");
        }
        for name in [
            "a.md", "b.app", "c.exe", "d.pptm", "~$b.pptx", "pdf", "e.png",
        ] {
            assert!(!is_paper(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn リンクから資料を探す() {
        let root = Path::new("/kb");
        let papers = [
            "/kb/深い/下/資料.pdf",
            "/kb/資料/資料.pdf",
            "/kb/仕事/発表 (1).pptx",
        ]
        .map(PathBuf::from);
        let find = |target: &str| {
            let found = find(target, Some(Path::new("/kb/仕事/概要.md")), root, &papers)?;
            Some(found.to_string_lossy().into_owned())
        };
        for (target, path) in [
            ("発表 (1).pptx", "/kb/仕事/発表 (1).pptx"),
            ("./発表 (1).pptx", "/kb/仕事/発表 (1).pptx"),
            ("../深い/下/資料.pdf", "/kb/深い/下/資料.pdf"),
            ("資料.pdf", "/kb/資料/資料.pdf"),
            ("下/資料.pdf", "/kb/深い/下/資料.pdf"),
        ] {
            assert_eq!(find(target).as_deref(), Some(path), "{target}");
        }
        for target in ["料.pdf", "ない.pdf", "/etc/a.pdf", "../../外.pdf", "資料"] {
            assert_eq!(find(target), None, "{target}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn 外のファイルは開かない() {
        use std::{fs, os::unix::fs::symlink};
        let dir = std::env::temp_dir().join(format!("kb-reader-papers-{}", std::process::id()));
        let root = dir.join("kb");
        fs::create_dir_all(&root).unwrap();
        fs::write(dir.join("外.pdf"), "").unwrap();
        fs::write(root.join("中.pdf"), "").unwrap();
        fs::write(root.join("道具.sh"), "").unwrap();
        symlink(dir.join("外.pdf"), root.join("外へ.pdf")).unwrap();
        symlink(root.join("道具.sh"), root.join("ふり.pdf")).unwrap();
        let can = |name: &str| can_open(&root.join(name), &root);
        let results = ["中.pdf", "外へ.pdf", "ふり.pdf", "ない.pdf"].map(can);
        fs::remove_dir_all(&dir).ok();
        assert_eq!(results, [true, false, false, false]);
    }
}
