//! 붙어 있는 디스크 (맥): 디스크 목록(붙은 자리, 출처, 용량, 네트워크 디스크인지). 검색 색인이 다른 디스크로 넘어가지 않을 때,
//! 네트워크 디스크 위의 폴더를 변경 기록 대신 시간마다 다시 훑을 때, 사이드바의 위치 구역이 쓴다.
//! 꺼진 네트워크 디스크를 기다리지 않는다 (MNT_NOWAIT)

use std::ffi::{CStr, c_int};

/// 붙어 있는 디스크 하나 (getfsstat)
pub struct Mount {
    /// 붙은 자리 ("/Volumes/USB")
    pub on: String,
    /// 어디서 왔나 (디스크 장치 "/dev/disk4s1", 공유 "//hong@nas.local/사진", NFS "nas:/export")
    pub from: String,
    /// 남은 바이트, 전체 바이트
    pub free: u64,
    pub total: u64,
    /// 이 맥에 붙은 디스크다 (네트워크 디스크가 아니다)
    pub local: bool,
}

/// 지금 붙어 있는 디스크들. 꺼진 네트워크 디스크를 기다리지 않는다 (MNT_NOWAIT: 맥이 알고 있는 값으로)
pub fn mounts() -> Vec<Mount> {
    // SAFETY: 받을 곳 없이 개수만 묻는다
    let n = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if n <= 0 {
        return Vec::new();
    }
    // 그사이 붙은 디스크를 위해 넉넉히
    let mut list: Vec<libc::statfs> = Vec::with_capacity(n as usize + 16);
    let bytes = (list.capacity() * std::mem::size_of::<libc::statfs>()) as c_int;
    // SAFETY: list의 칸만큼만 채운다
    let got = unsafe { libc::getfsstat(list.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    if got <= 0 {
        return Vec::new();
    }
    // SAFETY: getfsstat이 앞의 got칸을 채웠다
    unsafe { list.set_len(got as usize) };
    // SAFETY: 이름 칸들은 NUL로 끝나는 C 문자열이다
    let text = |s: &[std::ffi::c_char]| unsafe { CStr::from_ptr(s.as_ptr()) }.to_string_lossy().into_owned();
    list.iter()
        .map(|fs| {
            let block = u64::from(fs.f_bsize);
            Mount {
                on: text(&fs.f_mntonname),
                from: text(&fs.f_mntfromname),
                free: fs.f_bavail.saturating_mul(block),
                total: fs.f_blocks.saturating_mul(block),
                local: fs.f_flags & libc::MNT_LOCAL as u32 != 0,
            }
        })
        .collect()
}

/// path가 네트워크 디스크 위에 있는가 (가장 가까운 붙은 자리로 본다). 모르면 false
pub fn on_network(path: &str) -> bool {
    let p = std::path::Path::new(path);
    mounts().into_iter().filter(|m| p.starts_with(&m.on)).max_by_key(|m| m.on.len()).is_some_and(|m| !m.local)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 붙은 디스크 목록: 시동 디스크가 있고, 이 맥에 붙은 디스크로 보인다
    #[test]
    fn mounts_list_the_boot_disk_as_local() {
        let all = mounts();
        assert!(all.iter().any(|m| m.on == "/" && m.local && m.total > 0), "{:?}", all.iter().map(|m| &m.on).collect::<Vec<_>>());
        assert!(!on_network("/"));
        assert!(!on_network(&std::env::temp_dir().to_string_lossy()));
    }
}
