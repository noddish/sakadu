//! 압축 파일 읽기는 공용 코드(sakadu::archive_mac)에 있다. 이 시제품은 그것을 그대로 쓴다

pub use sakadu::archive_mac::{enterable, is_folder, list};
#[cfg(test)]
pub use sakadu::archive_mac::cache_dir;

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;

    /// 폴더 src를 그 폴더째 zip으로 묶는다 (Finder의 압축하기와 같은 도구. 확장 속성·리소스 포크는 넣지 않는다)
    pub(crate) fn ditto(src: &Path, zip: &str) {
        let ok = std::process::Command::new("/usr/bin/ditto").args(["-c", "-k", "--norsrc", "--keepParent"]).arg(src).arg(zip).status().unwrap().success();
        assert!(ok, "ditto made {zip}");
    }
}
