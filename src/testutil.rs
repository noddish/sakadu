//! 시험 도우미 (실행 파일 쪽 모듈들이 함께 쓴다)

use std::path::PathBuf;

/// 임시 폴더 안의 "sakadu-{tag}-{프로세스 번호}"를 비워 새로 만든다. 같은 프로세스의 시험끼리 겹치지 않게 tag를 다르게 준다
pub fn fresh_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sakadu-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
