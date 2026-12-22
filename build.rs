fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "SkubChat");
        res.set("FileDescription", "SkubChat - F-Chat Desktop Client");
        res.set("OriginalFilename", "SkubChat.exe");
        res.set("LegalCopyright", "Personal / Open Source");
        let _ = res.compile();
    }
}
