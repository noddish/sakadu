//! 파일 작업의 실행: 공용 코드(sakadu::jobs)에 맡긴다. 압축 파일에서 꺼내기만 이 시제품의 압축 엔진(crate::archive)으로 한다.
//! 창에서는 뒷줄 하나가 맡긴 순서대로 하나씩 부르고, 시험에서는 App::settle이 그 자리에서 부른다.
//! 시험에서는 공용 코드의 시험 장치를 켠다: 진짜 휴지통 대신 가짜 휴지통으로 보내고, 임시 폴더 밖은 건드리지 않는다

pub use sakadu::jobs::{Done, Fail, Job, Op, Then};
#[cfg(test)]
pub use sakadu::jobs::testing::{MID_MOVE, TRASH_FAILS, other_volume};

/// 작업 하나를 실행한다 (창에서는 뒷줄에서 부른다)
pub fn run(job: &Job) -> Result<Done, Fail> {
    #[cfg(test)]
    sakadu::jobs::testing::enable();
    match job {
        // 압축 파일은 읽기만 하고, 꺼낸 것은 임시 폴더 안의 새 폴더에만 쓴다
        Job::Extract { archive, items, .. } => crate::archive::extract(archive, items).map(|paths| Done::Extracted { paths }).map_err(Fail::Other),
        _ => sakadu::jobs::run(job),
    }
}
