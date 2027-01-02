//! ページに貼った画像（PNG と JPEG）を、開いているフォルダの中から探して読む。
//! フォルダの外とインターネットの画像は読まない。通信する部品は使っていない

use std::{
    collections::HashMap,
    fs::{File, metadata, read_dir},
    io::{BufReader, Seek},
    panic,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use gpui::RenderImage;
use image::{
    DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage,
    imageops::thumbnail,
};

use crate::diagram::Picture;
use crate::markdown::Embed;

/// 読むファイルの大きさの上限（バイト）
const MAX_BYTES: u64 = 50 * 1024 * 1024;
/// 読むときに使ってよいメモリの上限（バイト）。小さなファイルに巨大な画像を詰めたものを防ぐ
const MAX_MEMORY: u64 = 512 * 1024 * 1024;
/// 画面に渡す画像の、1辺と全体の上限（ピクセル）。超えるものは縮めておく
const MAX_SIDE: f32 = 8192.;
const MAX_PIXELS: f32 = 8_000_000.;

/// ファイルが変わったかを見分ける印（変えた日時と大きさ）
type Stamp = (Option<SystemTime>, u64);

/// 今のページの画像の控え。画面を描くたびに、探したり読んだりしないため
#[derive(Default)]
pub struct Photos {
    /// （ページのあるフォルダ、書いてある名前）から、見つけたファイル
    found: HashMap<(PathBuf, String), Option<PathBuf>>,
    /// 読んだ画像。読めなかったものは None
    read: HashMap<PathBuf, (Stamp, Option<Picture>)>,
    /// もう使わない画像。画面の部品が持っている分も、あとで片づける
    unused: Vec<Arc<RenderImage>>,
}

impl Photos {
    /// 書いてある画像を返す。見つからない、読めない、対象外のものは None
    pub fn get(&mut self, embed: &Embed, page: &Path, root: &Path) -> Option<Picture> {
        let dir = page.parent()?;
        let path = self
            .found
            .entry((dir.to_path_buf(), embed.src.clone()))
            .or_insert_with(|| locate(embed, dir, root))
            .clone()?;
        let (_, picture) = self
            .read
            .entry(path)
            .or_insert_with_key(|path| (stamp(path), read(path)));
        picture.clone()
    }

    /// 探し直す。変わっていない画像は、読み直さずにそのまま使う
    pub fn refresh(&mut self) {
        self.found.clear();
        let unused = &mut self.unused;
        self.read.retain(|path, (old, picture)| {
            let same = stamp(path) == *old;
            if !same {
                unused.extend(picture.take().map(|p| p.image));
            }
            same
        });
    }

    /// ページを移るとき。画像はメモリを使うので、手放す
    pub fn clear(&mut self) {
        self.found.clear();
        let pictures = self.read.drain().filter_map(|(_, (_, picture))| picture);
        self.unused.extend(pictures.map(|p| p.image));
    }

    pub fn take_unused(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.unused)
    }
}

fn stamp(path: &Path) -> Stamp {
    metadata(path)
        .map(|m| (m.modified().ok(), m.len()))
        .unwrap_or_default()
}

/// 画像のファイルを探す。返すのは、リンクをたどり終えた本当の場所で、必ず root の中
fn locate(embed: &Embed, dir: &Path, root: &Path) -> Option<PathBuf> {
    let target = if embed.wiki {
        embed.target.clone()
    } else {
        decode(&embed.target)
    };
    // `https:` や `C:`、`/` や `\` で始まるものは、ファイルに触る前に断る。
    // Windows では `\\server\...` を調べるだけで、ネットワークにつなぎに行ってしまう
    if target.contains(':') || target.starts_with(['/', '\\']) || !is_photo(&target) {
        return None;
    }
    let real_root = root.canonicalize().ok()?;
    let check = |from: &Path| {
        let path = root
            .join(inside(from, &target)?)
            .canonicalize()
            .ok()
            // シンボリックリンクの先が外なら、ここで外れる
            .filter(|path| path.starts_with(&real_root) && path.is_file())?;
        is_photo(&path.to_string_lossy()).then_some(path)
    };

    // ページと同じフォルダから見た場所、フォルダのいちばん上から見た場所の順
    let here = dir.strip_prefix(root).ok()?;
    if let Some(path) = check(here).or_else(|| check(Path::new(""))) {
        return Some(path);
    }
    // `![[画像.png]]` は、どのフォルダにあっても見つける。いくつかあれば浅いほう
    if !embed.wiki {
        return None;
    }
    let mut level = vec![PathBuf::new()];
    while !level.is_empty() {
        level = level.iter().flat_map(|dir| folders(root, dir)).collect();
        level.sort();
        if let Some(path) = level.iter().find_map(|dir| check(dir)) {
            return Some(path);
        }
    }
    None
}

/// root から見た dir の中のフォルダ。頭に `.` がつくものと、リンクは除く
fn folders(root: &Path, dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = read_dir(root.join(dir)) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| dir.join(e.file_name()))
        .collect()
}

/// from から target へ進んだ場所を、文字の上だけで計算する。`..` で上に出てしまうなら None
fn inside(from: &Path, target: &str) -> Option<PathBuf> {
    let mut path = from.to_path_buf();
    for part in Path::new(target).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                if !path.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(path)
}

fn is_photo(name: &str) -> bool {
    let name = name.to_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|e| name.ends_with(e))
}

/// `%20` のような書き方を、もとの文字に戻す
pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let hex = |at: usize| (*bytes.get(at)? as char).to_digit(16);
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (byte, ..) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// 画像を読む。中身が PNG か JPEG でないもの、大きすぎるもの、壊れているものは None
fn read(path: &Path) -> Option<Picture> {
    if metadata(path).ok()?.len() > MAX_BYTES {
        return None;
    }
    // 読む部品の不具合で止まっても、アプリごと落とさない
    let image = panic::catch_unwind(|| open(path)).ok()??;
    let (width, height) = (image.width() as f32, image.height() as f32);
    let scale = (MAX_SIDE / width.max(height))
        .min((MAX_PIXELS / (width * height)).sqrt())
        .min(1.);
    let mut pixels: RgbaImage = image.into_rgba8();
    if scale < 1. {
        let side = |length: f32| ((length * scale) as u32).max(1);
        pixels = thumbnail(&pixels, side(width), side(height));
    }
    // GPUI の画像は青・緑・赤の順
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Picture {
        image: Arc::new(RenderImage::new(vec![Frame::new(pixels)])),
        width,
    })
}

fn open(path: &Path) -> Option<DynamicImage> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let format = ImageReader::new(&mut file)
        .with_guessed_format()
        .ok()?
        .format()?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return None;
    }
    file.rewind().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_MEMORY);
    let mut reader = ImageReader::with_format(file, format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    if decoder.total_bytes() > MAX_MEMORY {
        return None;
    }
    // スマホの写真は、横向きのまま「回して見せて」と書いてあることがある
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{Inline, inline};
    use std::fs::{create_dir_all, remove_dir_all, write};

    /// 試すためのフォルダ。`kb` がナレッジベースで、`外.png` はその外にある
    struct Sample(PathBuf);

    impl Sample {
        fn new(name: &str) -> Self {
            let id = std::process::id();
            let dir = std::env::temp_dir().join(format!("kb-reader-photo-{name}-{id}"));
            let sample = Sample(dir);
            for file in [
                "外.png",
                "kb/上.png",
                "kb/ページ/となり.jpg",
                "kb/ページ/空 白 (1).png",
                "kb/深い/添付/図.PNG",
                "kb/深い/添付/もっと/図.png",
                "kb/.隠し/隠し.png",
            ] {
                sample.save(file, 4, 2);
            }
            sample
        }

        fn save(&self, file: &str, width: u32, height: u32) {
            let path = self.0.join(file);
            create_dir_all(path.parent().unwrap()).unwrap();
            DynamicImage::new_rgb8(width, height).save(path).unwrap();
        }

        /// ページに書いたとき、見つかるファイル（kb から見た場所）
        fn find(&self, written: &str) -> Option<String> {
            let root = self.0.join("kb");
            let path = locate(&embed(written), &root.join("ページ"), &root)?;
            let path = path.strip_prefix(root.canonicalize().unwrap()).unwrap();
            Some(path.to_string_lossy().replace('\\', "/"))
        }
    }

    impl Drop for Sample {
        fn drop(&mut self) {
            remove_dir_all(&self.0).ok();
        }
    }

    fn embed(written: &str) -> Embed {
        match inline(written).1.pop() {
            Some((_, Inline::Image(embed))) => embed,
            _ => panic!("画像として読めない：{written}"),
        }
    }

    #[test]
    fn フォルダの中の画像を見つける() {
        let sample = Sample::new("find");
        for (written, file) in [
            ("![[上.png]]", "上.png"),
            ("![[となり.jpg|300]]", "ページ/となり.jpg"),
            ("![[添付/図.PNG]]", "深い/添付/図.PNG"),
            ("![説明](となり.jpg)", "ページ/となり.jpg"),
            ("![説明](./../上.png)", "上.png"),
            ("![説明](上.png)", "上.png"),
            ("![](空%20白%20(1).png)", "ページ/空 白 (1).png"),
            ("![](<空 白 (1).png> \"題\")", "ページ/空 白 (1).png"),
        ] {
            assert_eq!(sample.find(written).as_deref(), Some(file), "{written}");
        }
        // 相対パスは、名前だけでほかのフォルダまで探さない
        assert_eq!(sample.find("![説明](図.PNG)"), None);
        assert_eq!(sample.find("![[ない.png]]"), None);
        assert_eq!(sample.find("![[隠し.png]]"), None);
    }

    #[test]
    fn フォルダの外とネットの画像は見ない() {
        let sample = Sample::new("outside");
        let outside = sample.0.join("外.png");
        assert!(outside.is_file());
        for written in [
            "![](../../外.png)".to_string(),
            "![[../../外.png]]".to_string(),
            "![](..%2F..%2F外.png)".to_string(),
            "![](../../kb/上.png)".to_string(),
            format!("![]({})", outside.display()),
            format!("![[{}]]", outside.display()),
            format!("![](file://{})", outside.display()),
            "![](https://example.com/a.png)".to_string(),
            "![[http://example.com/a.png]]".to_string(),
            "![](//example.com/a.png)".to_string(),
            r"![](\\example.com\a\a.png)".to_string(),
            "![](data:image/png;base64,AAAA.png)".to_string(),
        ] {
            assert_eq!(sample.find(&written), None, "{written}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn リンクは先が中にあるときだけ() {
        use std::os::unix::fs::symlink;
        let sample = Sample::new("link");
        let kb = sample.0.join("kb");
        sample.save("外のフォルダ/秘密.png", 4, 2);
        symlink(sample.0.join("外.png"), kb.join("ページ/外へ.png")).unwrap();
        symlink(sample.0.join("外のフォルダ"), kb.join("ページ/外")).unwrap();
        symlink(kb.join("上.png"), kb.join("ページ/中へ.png")).unwrap();
        assert_eq!(sample.find("![[外へ.png]]"), None);
        assert_eq!(sample.find("![](外へ.png)"), None);
        assert_eq!(sample.find("![](外/秘密.png)"), None);
        assert_eq!(sample.find("![[秘密.png]]"), None);
        assert_eq!(sample.find("![](中へ.png)").as_deref(), Some("上.png"));
    }

    #[test]
    fn 読めないものは_止まらずにあきらめる() {
        let sample = Sample::new("broken");
        let file = |name: &str| sample.0.join(name);
        write(file("文字.png"), "画像ではない").unwrap();
        write(file("空.png"), "").unwrap();
        write(file("別の形.png"), b"GIF89a\x01\x00\x01\x00\x00\x00\x00;").unwrap();
        let mut half = std::fs::read(file("外.png")).unwrap();
        half.truncate(half.len() / 2);
        write(file("途中まで.png"), half).unwrap();
        for name in [
            "文字.png",
            "空.png",
            "別の形.png",
            "途中まで.png",
            "ない.png",
        ] {
            assert!(read(&file(name)).is_none(), "{name}");
        }
    }

    #[test]
    fn 大きい画像は縮めて持つ() {
        let sample = Sample::new("large");
        sample.save("大きい.jpg", 5000, 4000);
        let picture = read(&sample.0.join("大きい.jpg")).unwrap();
        let size = picture.image.size(0);
        assert_eq!(picture.width, 5000.);
        assert!(size.width.0 as f32 * size.height.0 as f32 <= MAX_PIXELS);
    }

    #[test]
    fn 変わった画像だけ読み直す() {
        let sample = Sample::new("refresh");
        let (root, page) = (sample.0.join("kb"), sample.0.join("kb/ページ/a.md"));
        let embed = embed("![[上.png]]");
        let mut photos = Photos::default();
        let first = photos.get(&embed, &page, &root).unwrap();
        photos.refresh();
        let same = photos.get(&embed, &page, &root).unwrap();
        assert!(Arc::ptr_eq(&first.image, &same.image));
        assert!(photos.take_unused().is_empty());

        sample.save("kb/上.png", 90, 70);
        photos.refresh();
        assert_eq!(photos.get(&embed, &page, &root).unwrap().width, 90.);
        assert_eq!(photos.take_unused().len(), 1);
        photos.clear();
        assert_eq!(photos.take_unused().len(), 1);
    }
}
