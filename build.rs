//! 本体をビルドする前に動く。Windows のときだけ、.exe にアイコンと名前を入れる
//! （Mac は scripts/mac-app.sh で .app の形にするときに入れる）

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        // 1番のアイコンになり、GPUI がウィンドウとタスクバーにも使う
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/icon.ico")
            .set("FileDescription", "KB Reader")
            .set("ProductName", "KB Reader");
        // アイコンが入らなくても、アプリは使えるので、ビルドは止めない
        if let Err(error) = resource.compile() {
            println!("cargo:warning=アイコンを入れられませんでした：{error}");
        }
    }
}
