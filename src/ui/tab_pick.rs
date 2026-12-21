//! 탭 줄에서 여러 개 고르기 (#159): 고르는 규칙, 닫은 뒤의 지금 탭, 고른 탭을 한 덩어리로 옮긴 차례.
//! Windows(`src/app/tabs.rs`)와 맥 앱이 함께 쓴다. 탭은 번호(그 칸의 차례)로 다룬다

/// 탭 id가 tab_ids 차례로 늘어선 칸에서 고른 탭 번호: pick에 든 것과 지금 탭 (작은 것부터)
pub fn picked_indices(tab_ids: &[u64], active: usize, pick: &[u64]) -> Vec<usize> {
    (0..tab_ids.len()).filter(|&i| i == active || pick.contains(&tab_ids[i])).collect()
}

/// 탭을 Ctrl·Shift+클릭했을 때 새로 고른 탭 번호 (#159. 지금 탭은 바뀌지 않는다).
/// Shift: 지금 탭부터 누른 탭까지 (Ctrl도 누르면 고른 것에 더한다). Ctrl: 누른 탭을 넣거나 뺀다 (지금 탭은 뺄 수 없다)
pub fn pick_click(n: usize, active: usize, picked: &[usize], t: usize, ctrl: bool, shift: bool) -> Vec<usize> {
    if t >= n {
        return picked.to_vec();
    }
    let mut out: Vec<usize> = if shift {
        let range = active.min(t)..=active.max(t);
        if ctrl { picked.iter().copied().chain(range).collect() } else { range.collect() }
    } else if ctrl && t != active {
        if picked.contains(&t) { picked.iter().copied().filter(|&i| i != t).collect() } else { picked.iter().copied().chain([t]).collect() }
    } else {
        picked.to_vec()
    };
    out.push(active);
    out.sort_unstable();
    out.dedup();
    out
}

/// 탭이 n개인 칸에서 closing(작은 것부터)을 닫은 뒤의 지금 탭: 남은 탭 차례의 번호.
/// 지금 탭이 남으면 그 탭, 닫히면 그 자리 뒤의 첫 남은 탭(없으면 마지막 남은 탭). 남는 탭이 없으면 None
pub fn active_after_close(n: usize, active: usize, closing: &[usize]) -> Option<usize> {
    let left: Vec<usize> = (0..n).filter(|i| !closing.contains(i)).collect();
    if left.is_empty() {
        return None;
    }
    Some(match left.iter().position(|&i| i == active) {
        Some(k) => k,
        None => left.iter().position(|&i| i > active).unwrap_or(left.len() - 1),
    })
}

/// 탭이 n개인 칸에서 picked(작은 것부터)를 원래 차례의 at 앞으로 한 덩어리로 옮긴 차례 (옛 번호들. at은 0..=n)
pub fn moved_order(n: usize, picked: &[usize], at: usize) -> Vec<usize> {
    let mut out: Vec<usize> = (0..at.min(n)).filter(|i| !picked.contains(i)).collect();
    out.extend(picked.iter().copied().filter(|&i| i < n));
    out.extend((at.min(n)..n).filter(|i| !picked.contains(i)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked_indices_keep_active_and_skip_gone_ids() {
        // 탭 id 10, 11, 12, 13. 지금 탭은 1번(11)
        assert_eq!(picked_indices(&[10, 11, 12, 13], 1, &[]), vec![1]);
        assert_eq!(picked_indices(&[10, 11, 12, 13], 1, &[13, 10]), vec![0, 1, 3]);
        // 닫히거나 옮겨진 id(99)는 건너뛴다
        assert_eq!(picked_indices(&[10, 11, 12, 13], 1, &[99, 12]), vec![1, 2]);
    }

    #[test]
    fn pick_click_rules() {
        // 탭 5개, 지금 탭 1번
        // Ctrl: 넣고 빼기
        assert_eq!(pick_click(5, 1, &[1], 3, true, false), vec![1, 3]);
        assert_eq!(pick_click(5, 1, &[1, 3], 3, true, false), vec![1]);
        // Ctrl+지금 탭: 뺄 수 없다
        assert_eq!(pick_click(5, 1, &[1, 3], 1, true, false), vec![1, 3]);
        // Shift: 지금 탭부터 누른 탭까지 (앞서 고른 것은 바뀐다)
        assert_eq!(pick_click(5, 1, &[1, 4], 3, false, true), vec![1, 2, 3]);
        assert_eq!(pick_click(5, 3, &[3], 0, false, true), vec![0, 1, 2, 3]);
        // Ctrl+Shift: 고른 것에 그 범위를 더한다
        assert_eq!(pick_click(5, 1, &[1, 4], 2, true, true), vec![1, 2, 4]);
        // 없는 탭 번호: 그대로
        assert_eq!(pick_click(5, 1, &[1, 3], 9, true, false), vec![1, 3]);
    }

    #[test]
    fn active_after_close_picks_next_left_tab() {
        // 지금 탭(2)이 남는다: 앞의 0을 닫았으니 1
        assert_eq!(active_after_close(5, 2, &[0]), Some(1));
        // 지금 탭(1)을 닫는다: 그 뒤의 첫 남은 탭(4) → 남은 차례 [0, 4]의 1
        assert_eq!(active_after_close(5, 1, &[1, 2, 3]), Some(1));
        // 뒤에 남은 탭이 없으면 마지막 남은 탭
        assert_eq!(active_after_close(5, 4, &[3, 4]), Some(2));
        // 다 닫으면 None (부르는 쪽이 시작 화면 탭을 둔다)
        assert_eq!(active_after_close(3, 0, &[0, 1, 2]), None);
    }

    #[test]
    fn moved_order_keeps_block_together() {
        // [0 1 2 3 4]에서 1, 3을 4 앞으로
        assert_eq!(moved_order(5, &[1, 3], 4), vec![0, 2, 1, 3, 4]);
        // 맨 앞으로, 맨 뒤로
        assert_eq!(moved_order(5, &[2, 4], 0), vec![2, 4, 0, 1, 3]);
        assert_eq!(moved_order(5, &[0, 1], 5), vec![2, 3, 4, 0, 1]);
        // 덩어리 안쪽 자리에 놓으면 떨어져 있던 것이 붙는다
        assert_eq!(moved_order(5, &[1, 3], 2), vec![0, 1, 3, 2, 4]);
    }
}
