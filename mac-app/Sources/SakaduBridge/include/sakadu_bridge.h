// 사카두 맥 앱과 Rust 공용 코드 사이의 C 연결부 (mac-app/bridge/src/lib.rs와 짝).
// 글자는 UTF-8, 끝에 NUL. Rust가 돌려준 것은 같은 이름의 *_free로 돌려준다.
// 빌린 포인터(이름, 배열)는 그 묶음을 풀거나 다시 정렬하기 전까지만 쓴다.
#ifndef SAKADU_BRIDGE_H
#define SAKADU_BRIDGE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "sakadu_links.h"

#ifdef __cplusplus
extern "C" {
#endif

// ── 판 ──
const char *sakadu_core_version(void);
void sakadu_string_free(char *s);

// ── 디자인 (색·크기·글자·아이콘) ──
// 값의 단일 출처는 공용 코드다 (docs/design-rules.md). Windows와 같은 값을 꺼내 준다.
typedef struct SakaduRgba { float r, g, b, a; } SakaduRgba;  // sRGB 0~1

// palette::Theme의 색 역할 (sunk: 칸이 여럿일 때 지금 칸이 아닌 칸의 면)
typedef struct SakaduTheme {
    SakaduRgba window, pane, sunk, strip, field, text, dim, faint, border, hover;
    SakaduRgba sel, sel_text, sel_inactive, accent, accent_soft, thumb, pane_border, chip_text, focus, control;
    SakaduRgba picked;  // 함께 고른 탭의 바탕 (#159)
} SakaduTheme;

// accent: 강조 색 키("blue", "green" …, "system". NULL·모르는 키는 파랑). system_accent: 맥의 강조 색 ("system"일 때. a가 0이면 없음)
void sakadu_theme(bool dark, const char *accent, SakaduRgba system_accent, SakaduTheme *out);
bool sakadu_accent_color(const char *key, bool dark, SakaduRgba *out);  // 이름 있는 강조 색(작업 공간 색). "system"·모르는 키는 false
SakaduRgba sakadu_ink_on(SakaduRgba bg);  // 색 면(작업 공간 타일) 위의 그림 색: 흰색과 검정 가운데 더 또렷한 쪽

typedef struct SakaduMetrics {
    float sp_hair, sp_xs, sp_s, sp_m, sp_l, sp_xl;
    float icon, logo_size, workbar_h, margin, gap;
    float head_h, path_h, header_h, row_h, foot_h, nav_w, scroll_w, list_r_inset;
    float radius, r_pane, r_ctrl, r_row, focus_w, a_hover, a_press, a_disabled;
    float bar_w, side_row_h, side_header_h, side_label_h, indent;
    float tool_h, tool_w, rail_item, rail_pitch, card_w;
    float menu_row_h, menu_pad, menu_sep_h, menu_min_w;
    float shadow_s_depth, shadow_s_strength, shadow_m_depth, shadow_m_strength;  // SHADOW_S, SHADOW_M (번지는 길이, 진하기)
    float active_border_mix, tab_sep_alpha;  // 지금 칸 테두리에 섞는 강조 색의 양, 탭 사이 구분선의 진하기
    float tab_sep_h, chev_w, crumb_pad, view_w;  // 탭 사이 구분선 높이, 경로 조각 사이 꺾쇠 폭, 조각 안 여백, 보기 단추 폭
    float find_w;  // 칩 줄 돋보기 폭
    float tool_r;  // 작업 막대 단추 묶음의 모서리 (폭·높이는 위의 tool_w·tool_h)
    float side_label_l, side_row_pad;  // 사이드바 줄: 이름이 시작하는 x, 아이콘 앞 여백
    float side_hint_h, side_divider_h;  // 고정한 것이 없을 때의 안내 자리, 두 묶음 사이 구분 줄
    float side_gauge_w, side_gauge_h;  // 드라이브 줄의 용량 막대
    float rail_r, rail_ring_gap, rail_image_inset;  // 작업 공간 레일: 모서리, 지금 공간 고리까지 거리, 고른 그림을 들이는 폭
    // 회전판: 전체 높이, 타일 한 변(가운데·첫째 옆·둘째 옆)과 모서리, ‹ › 단추 한 변
    float carousel_h, carousel_tile[3], carousel_tile_r[3], carousel_arrow;
    float switch_icon, ws_compact;  // 목록 단추 안의 공간 아이콘, 사이드바를 접었을 때 남는 지금 공간 단추
    float name_scroll_min;  // 좁은 칸을 옆으로 밀어 볼 때(widecols) 이름 열에 남기는 폭
} SakaduMetrics;
SakaduMetrics sakadu_metrics(void);
float sakadu_side_common_top(float upper_h, float lower_h, float list_h, float gap);  // 아래 묶음이 시작하는 y (짧으면 바닥에 붙는다)

// 글자 단계 (typo): which 0 제목, 1 본문, 2 굵은 본문, 3 날짜·크기 열, 4 작은 글, 5 썸네일 이름, 6 구역 이름.
// weight 400·600, tnum 고정폭 숫자, align 0 왼쪽·1 오른쪽·2 가운데
typedef struct SakaduTypeStyle { float size; uint32_t weight; bool tnum; uint32_t align; } SakaduTypeStyle;
bool sakadu_type_style(uint32_t which, SakaduTypeStyle *out);

// 사카두 아이콘 (icons): 판(view × view) 위의 경로들. 조각 kind 0 옮기기·1 선(점 하나), 2 3차 곡선(조절점 둘·끝점), 3 닫기.
// paint 0 선만(둥근 끝·이음), 1 칠하고 같은 선도, 2 칠하기만. 돌려준 것은 앱이 끝날 때까지 유효하다 (풀지 않는다)
typedef struct SakaduSeg { uint32_t kind; float pts[6]; } SakaduSeg;
typedef struct SakaduIconPath { uint32_t paint; const SakaduSeg *segs; size_t count; } SakaduIconPath;
typedef struct SakaduIcon { const SakaduIconPath *paths; size_t count; float view; } SakaduIcon;
const SakaduIcon *sakadu_icon(const char *name);  // "chevron-left", "ws-day" …. 없으면 NULL
size_t sakadu_icon_count(void);
const char *sakadu_icon_name(size_t i);  // 넘으면 NULL
float sakadu_icon_stroke(float size);  // size로 그릴 때의 선 굵기

// ── 자리 계산 (Windows와 같은 공용 계산 sakadu::ui. 좌표는 위가 0) ──
typedef struct {
    float l, t, r, b;
} SakaduRect;

// 칸 배치: area 안에 화면 나누기 layout(저장 번호)의 칸 자리를 칸 번호 차례로 out에. 칸 수를 돌려준다
size_t sakadu_pane_rects(SakaduRect area, float split_x, float split_y, uint8_t layout, SakaduRect *out, size_t cap);
// 칸 사이 틈: 있는 것을 비트로 (1 세로, 2 가로, 4 두 줄이 만나는 곳). 받을 곳은 null이어도 된다
uint8_t sakadu_splitters(SakaduRect area, float split_x, float split_y, uint8_t layout, SakaduRect *vertical, SakaduRect *horizontal, SakaduRect *cross);
void sakadu_split_range(float *min, float *max);  // 나눔 비율의 범위 (workspaces::SPLIT_RANGE)

// 칸 안 자리 (Windows 짜임): 폭 0은 없는 것
typedef struct {
    SakaduRect head, back, fwd, up, refresh, crumb, copy, view, header, list, foot, status;
    SakaduRect address;  // 경로 입력 상자
    SakaduRect filter;   // 걸러 보는 중의 필터 칩
} SakaduPaneGeom;

SakaduPaneGeom sakadu_pane_geom(SakaduRect pane);
SakaduRect sakadu_chip_strip(SakaduRect pane, float right);  // 탭 칩과 새 탭이 놓일 곳 (오른쪽 right 폭은 뺀다)
float sakadu_tab_natural_w(float text_w, size_t tabs);       // 이름에 맞춘 탭 칩 폭
SakaduRect sakadu_find_button(SakaduRect pane, SakaduRect right);  // 칩 줄의 돋보기 (자리가 없으면 폭 0)
// 탭 칩 자리를 out(n개)에 (가려진 칩은 폭 0). 새 탭(+) 자리를 돌려준다
SakaduRect sakadu_tab_rects(SakaduRect strip, const float *natural, size_t n, size_t active, SakaduRect *out);
// 가려진 탭이 있는 쪽(back: 앞쪽) 끝의 표시 자리. chips는 sakadu_tab_rects가 적은 칩 n개. 없으면 폭 0
SakaduRect sakadu_tab_more(const SakaduRect *chips, size_t n, bool back);
SakaduRect sakadu_tab_close_rect(SakaduRect chip);           // 탭 칩 안의 닫기 단추
// 경로 조각 자리 (ui::crumb_layout): 자리 (x0, x1)를 out에 둘씩 적고 그 수를 돌려준다. first: 보이는 첫 조각, ellipsis: 맨 앞이 "…" 자리
size_t sakadu_crumb_layout(const float *widths, size_t n, SakaduRect area, float *out, size_t cap, size_t *first, bool *ellipsis);

// 작업 막대 (높이 workbar_h, 막대 안의 좌표)
typedef struct {
    float left, right;
    bool nav, up, refresh, new_folder, hidden, preview, search;
    float search_w;
} SakaduToolbarSpec;

typedef struct {
    SakaduRect nav, back, fwd, up, refresh, layout, tools, new_folder, hidden, preview, search;
} SakaduToolbarGeom;

SakaduToolbarGeom sakadu_toolbar_geom(SakaduToolbarSpec spec);  // 자리가 모자라면 Windows와 같은 차례로 단추를 뺀다

// ── 폴더 읽기 ──
#define SAKADU_ENTRY_DIR 1u
#define SAKADU_ENTRY_HIDDEN 2u
#define SAKADU_ENTRY_TOP 4u   // 이 폴더에서 맨 위에 고정한 항목

// 정렬 값(sort_key)은 세션 파일의 것 그대로다: 아래 네 비트는 정렬 기준(0 이름, 1 고친 날짜, 2 종류, 3 크기, 4 만든 날짜),
// 위 네 비트는 분류 방법(0 없음, 1 이름, 2 고친 날짜, 3 종류, 4 크기, 5 만든 날짜).
// 차례는 공용 규칙(pane::order): 맨 위 고정 → 분류 묶음 → 폴더 먼저 → 정렬 기준 → 이름
typedef struct SakaduEntry {
    const char *name;   // 디스크에 적힌 이름 그대로
    uint64_t size;      // 바이트 (폴더는 0)
    int64_t modified;   // 유닉스 초 (모르면 0)
    int64_t created;    // 만든 때, 유닉스 초 (모르면 0: 압축 파일 안)
    uint64_t file_id;   // inode (모르면 0)
    uint32_t flags;     // SAKADU_ENTRY_*
    const char *target; // 펼친 하위 항목의 전체 경로 (보는 폴더의 항목이면 NULL)
    uint8_t depth;      // 보는 폴더의 항목은 0, 그 아래는 1~32
    bool expanded;      // 펼쳐 둔 폴더
} SakaduEntry;

typedef struct SakaduListing SakaduListing;

// 오래 걸릴 수 있다: 메인 줄이 아닌 곳에서 부른다. 압축 파일 자체나 그 안이면 압축 파일 안을 읽는다. 실패하면 NULL, error에 까닭 (sakadu_string_free)
SakaduListing *sakadu_list_dir(const char *path, bool show_hidden, uint8_t sort_key, bool sort_desc, char **error);
// Link id의 파일을 묶인 폴더 member에서 본 목록: 그 폴더가 함께 보는 좁힌 파일을 섞는다 (target이 전체 경로, 이름표는 sakadu_listing_tag).
SakaduListing *sakadu_link_listing(const char *id, const char *member, bool show_hidden, uint8_t sort_key, bool sort_desc, char **error);
// Link id에 묶인 폴더 member의 목록. 묶이지 않은 폴더이거나 심볼릭 링크로 바뀌었으면 읽지 않는다.
SakaduListing *sakadu_link_member_listing(const char *id, const char *member, bool show_hidden, uint8_t sort_key, bool sort_desc, char **error);
const char *sakadu_listing_tag(const SakaduListing *l, size_t i);   // i번째 줄의 이름표 ("봄과"). 없으면 NULL
const char *sakadu_listing_part(const SakaduListing *l, size_t i);  // 섞은 범위 폴더의 경로 (폴더 감시용). 넘으면 NULL
// 트리 보기에서 dir을 펴고 이미 읽은 children의 바로 아래 항목을 복사한다. 부모부터 차례로 부른다.
// 성공하면 앞서 빌린 배열·경로·머리글을 다시 받는다. 압축 파일 안과 이미 펼친 폴더는 받지 않는다.
bool sakadu_listing_expand(SakaduListing *listing, const char *dir, const SakaduListing *children, uint8_t sort, bool desc);
void sakadu_listing_sort(SakaduListing *l, uint8_t sort_key, bool sort_desc);
size_t sakadu_listing_count(const SakaduListing *l);
// 걸러 보기 (이 폴더에서 거르기): 이름에 text가 든 것만 남기고 다시 늘어놓는다. 빈 글자나 NULL이면 푼다.
// 대소문자를 가리지 않고 한글은 합친 꼴로 맞춘다 (Windows와 같은 규칙). 앞서 빌린 항목 배열은 더 쓰지 않는다.
void sakadu_listing_filter(SakaduListing *l, const char *text, uint8_t sort_key, bool sort_desc);
// 거르기 전의 항목 수
size_t sakadu_listing_total(const SakaduListing *l);
// 숨김이라 목록에서 뺀 항목 수 (숨김 항목 보기를 켜고 읽었으면 0)
size_t sakadu_listing_hidden(const SakaduListing *l);
// 폴더별 '맨 위에 고정' (folder-tops.txt). l의 항목 paths(전체 경로)를 고정하거나 풀고 바로 저장한다. 바뀌었으면 true.
// 보는 폴더의 항목은 그 폴더에, 트리 보기에서 펼친 폴더의 하위 항목은 그 폴더에 적는다 (여러 폴더면 한 번에. 하나라도 꽉 차면 그대로).
// note에 알릴 말 (없으면 NULL, sakadu_string_free), failed에 하지 못했는지. 압축 파일 안이면 아무것도 하지 않는다.
// 바뀐 뒤에는 그 폴더를 보이는 목록마다(sakadu_listing_shows_dir) sakadu_listing_retop을 부른다 (고정을 다시 읽고 다시 늘어놓는다).
// 이름 바꾸기·옮기기와 그 되돌리기는 파일 작업 창구가 알아서 따라간다
bool sakadu_tops_change(const SakaduListing *l, const char *const *paths, size_t n, bool on, char **note, bool *failed);
// 이 목록이 폴더 dir을 보이고 있는지: 보는 폴더이거나 트리 보기에서 펼쳐 둔 폴더
bool sakadu_listing_shows_dir(const SakaduListing *l, const char *dir);
void sakadu_listing_retop(SakaduListing *l, uint8_t sort_key, bool sort_desc);
// 목록 맨 위의 고정한 줄들(높이 band)이 스크롤해도 목록 위에 남을지 (list_h: 목록 높이. 절반을 넘으면 함께 스크롤한다)
bool sakadu_pin_band_freezes(float band, float list_h);
// 트리 보기에서 목록 위에 붙는 폴더 줄 (#225, Windows와 같은 규칙). 많아야 SAKADU_STUCK_MAX개.
// 자리는 목록이 보이는 위 끝(열 머리 아래)에서 잰다. top은 줄의 위 끝(밀려나는 중이면 seen_top보다 위), seen_*은 보이는 부분
#define SAKADU_STUCK_MAX 3
typedef struct {
    size_t row;
    float top;
    float seen_top;
    float seen_bottom;
} SakaduStuckRow;
// scroll만큼 내렸을 때 붙는 줄들을 위에서부터 out(cap개)에 적고 개수를 돌려준다. row_h: 줄, head_h: 분류 머리글, list_h: 목록이 보이는 높이
size_t sakadu_listing_stuck(const SakaduListing *l, float row_h, float head_h, float list_h, float scroll, SakaduStuckRow *out, size_t cap);
// 그 줄로 스크롤할 때 위에 비워 둘 높이 (그 줄이 든 폴더들이 붙는 자리. 따라오는 고정한 줄의 높이는 빼고)
float sakadu_listing_stuck_room(const SakaduListing *l, size_t row, float row_h, float head_h, float list_h);
// 붙은 폴더 줄이 가릴 수 있는 가장 큰 높이 (한 화면 넘길 때 이만큼 덜 넘긴다)
float sakadu_listing_stuck_max(const SakaduListing *l, float row_h, float head_h, float list_h);
// 분류 묶음 (분류를 끄면 0개). 머리글은 묶음을 풀거나 다시 정렬할 때까지 유효. start·len은 항목 배열에서의 자리
size_t sakadu_listing_section_count(const SakaduListing *l);
const char *sakadu_listing_section(const SakaduListing *l, size_t i, size_t *start, size_t *len);
const SakaduEntry *sakadu_listing_entries(const SakaduListing *l);
void sakadu_listing_free(SakaduListing *l);

// ── 줄 묶음 (즐겨찾기, 작업 공간의 고정·탭) ──
typedef struct SakaduRow {
    uint32_t kind;      // 0 항목, 1 묶음 머리
    bool collapsed;     // 묶음 머리가 접혀 있는지
    bool is_dir;
    const char *name;
    const char *path;
} SakaduRow;

typedef struct SakaduRows SakaduRows;

size_t sakadu_rows_count(const SakaduRows *r);
const SakaduRow *sakadu_rows_items(const SakaduRows *r);
void sakadu_rows_free(SakaduRows *r);

// ── 압축 파일 ──
char *sakadu_archive_of(const char *path);  // 압축 파일 자체나 그 안이면 그 압축 파일 (sakadu_string_free), 아니면 NULL
bool sakadu_archive_name(const char *name);  // 이름이 압축 파일의 것인지 (확장자만 본다)
bool sakadu_archive_enterable(const char *path);  // 폴더처럼 들어갈 압축 파일인지. 파일을 읽는다: 뒷줄에서
// 압축 파일 안의 항목들을 새 임시 폴더에 꺼낸다 (뒷줄에서). 줄의 path가 꺼낸 경로 (같은 차례). 실패하면 NULL, error에 알릴 말
SakaduRows *sakadu_archive_extract(const char *archive, const char *const *paths, size_t n, char **error);
const char *sakadu_archive_note(uint32_t which);  // 0 읽기만 해요, 1 꺼내는 중, 2 훑어볼 수 없어요, 3 꺼내기를 그만뒀어요 (풀지 않는다)
void sakadu_archive_cancel(void);        // 지금 꺼내는 것과 기다리는 꺼내기를 모두 그만두게 한다 (Esc)
void sakadu_archive_reset_cancel(void);  // 그만두라는 표시를 내린다: 맡긴 꺼내기가 다 끝났을 때
void sakadu_archive_clean_old(void);     // 앞서 끈 사카두가 남긴 꺼낸 폴더를 치운다 (하루 지난 것만). 뒷줄에서

// ── 즐겨찾기 ──
SakaduRows *sakadu_favorites_load(void);
bool sakadu_favorites_exist(void);  // 파일이 없을 때만 앱이 맥의 기본 폴더들을 보인다
// 넣고 저장한다: 새로 넣은 개수 (저장하지 못했으면 -1, error는 sakadu_string_free로 푼다)
intptr_t sakadu_favorites_add(const char *const *paths, const bool *is_dirs, size_t n, char **error);
bool sakadu_favorites_remove(const char *path, char **error);
// 줄의 차례 (sakadu_favorites_load): 그룹 없는 항목들, 그다음 그룹마다 머리 줄(kind 1)과 그 안의 항목들 (접힌 그룹도). 그룹 번호는 머리 줄의 차례.
// 아래는 모두 고치고 저장한다: 바뀌었으면 true (저장하지 못했으면 false이고 error에 까닭)
bool sakadu_favorites_name(const char *path, const char *name, char **error);              // 빈 이름이면 경로의 끝 이름으로
bool sakadu_favorites_move(const char *path, intptr_t group, size_t index, char **error);  // group이 음수면 그룹 없음, index는 빼낸 뒤의 자리
// 끌어 놓기: gap은 즐겨찾기 구역의 보이는 줄(끄는 줄도 센다) 사이 틈의 번호 (0이면 맨 위). 그룹은 그룹끼리만 자리를 바꾼다
bool sakadu_favorites_drop(const char *path, size_t gap, char **error);
bool sakadu_favorites_group_drop(size_t g, size_t gap, char **error);
intptr_t sakadu_favorites_group_add(char **error);                                         // '새 그룹'을 맨 끝에. 그 번호 (못 했으면 -1)
bool sakadu_favorites_group_name(size_t g, const char *name, char **error);                // 빈 이름이면 그대로
bool sakadu_favorites_group_collapse(size_t g, bool collapsed, char **error);
bool sakadu_favorites_group_move(size_t from, size_t to, char **error);                    // to는 옮긴 뒤의 자리
bool sakadu_favorites_group_remove(size_t g, bool keep_items, char **error);               // keep_items면 그룹만 풀고, 아니면 안의 것도 지운다

// ── 작업 공간 ──
typedef struct SakaduWorkspaces SakaduWorkspaces;

SakaduWorkspaces *sakadu_workspaces_load(void);
size_t sakadu_workspaces_count(const SakaduWorkspaces *w);
intptr_t sakadu_workspaces_current(const SakaduWorkspaces *w);  // 비었으면 -1
const char *sakadu_workspace_name(const SakaduWorkspaces *w, size_t i);
const char *sakadu_workspace_color(const SakaduWorkspaces *w, size_t i);
SakaduRows *sakadu_workspace_pins(const SakaduWorkspaces *w, size_t i);
// 화면 나누기 번호: 0 한 칸, 1 좌우 두 칸, 2 위아래 두 칸, 3 세 칸, 4 네 칸
uint8_t sakadu_workspace_layout(const SakaduWorkspaces *w, size_t i);
size_t sakadu_workspace_active_pane(const SakaduWorkspaces *w, size_t i);
bool sakadu_workspace_hidden(const SakaduWorkspaces *w, size_t i);
size_t sakadu_workspace_pane_count(const SakaduWorkspaces *w, size_t i);
// p번 칸의 탭들. 지금 탭, 정렬 열과 내림차순, 보기(0 자세히, 1 큰 아이콘, 2 아주 큰 아이콘, 3 보통 아이콘, 4 작은 아이콘, 5 간단히)
SakaduRows *sakadu_workspace_pane(const SakaduWorkspaces *w, size_t i, size_t p, size_t *active, uint8_t *sort_key, bool *sort_desc, uint8_t *view);
void sakadu_workspaces_free(SakaduWorkspaces *w);

// 지금 화면을 작업 공간에 적고 저장한다 (화면 줄에서만 부른다)
typedef struct SakaduScreen SakaduScreen;
SakaduScreen *sakadu_screen_new(uint8_t layout, size_t active, bool show_hidden);
void sakadu_screen_pane(SakaduScreen *s, const char *const *tabs, size_t n, size_t active, uint8_t sort_key, bool sort_desc, uint8_t view);
// 칸 사이 나눔 자리 (0~1의 비율: x는 세로 줄, y는 가로 줄. 나란히 세 칸이면 y가 둘째 세로 줄). 넣지 않으면 있던 자리를 둔다
void sakadu_screen_split(SakaduScreen *s, float x, float y);
/// 미리 보기 창(⌥P)이 열려 있는지와 고정한 파일 (pin은 null이면 고정 없음). 넣지 않으면 그 공간에 있던 값을 둔다
void sakadu_screen_preview(SakaduScreen *s, bool on, const char *pin);
// 방금 넣은 칸의 열 너비 (날짜, 종류, 크기). 넣지 않은 칸은 있던 너비를 둔다
void sakadu_screen_cols(SakaduScreen *s, float date, float kind, float size);
// 그 칸에 적힌 열 너비를 out의 세 자리에 (날짜, 종류, 크기. 날짜의 0은 '알아서'). 고친 적이 없으면 false
bool sakadu_workspace_pane_cols(const SakaduWorkspaces *w, size_t i, size_t p, float *out);
void sakadu_screen_free(SakaduScreen *s);
void sakadu_workspaces_follow(SakaduWorkspaces *w, const SakaduScreen *screen);  // 공간이 없으면 '기본'이 생긴다
bool sakadu_workspaces_switch(SakaduWorkspaces *w, size_t i);                    // 먼저 follow로 지금 화면을 적어 둔다
intptr_t sakadu_workspaces_add(SakaduWorkspaces *w, const char *title);          // 지금 화면으로 새 공간, 그리로 옮긴다
// 지금 공간의 고정 켜고 끄기: 1 고정했다, 0 풀었다, -1 한 일이 없다
// 지금 공간의 고정한 줄: 이름 붙이기(빈 이름이면 경로의 끝 이름), 틈에 끌어 놓기(틈은 끄는 줄도 센 번호). 바뀌었으면 true
bool sakadu_workspaces_name_pin(SakaduWorkspaces *w, const char *path, const char *name);
bool sakadu_workspaces_drop_pin(SakaduWorkspaces *w, const char *path, size_t gap);
int32_t sakadu_workspaces_toggle_pins(SakaduWorkspaces *w, const char *const *paths, const bool *is_dirs, size_t n);
bool sakadu_workspaces_pinned(const SakaduWorkspaces *w, const char *path);
bool sakadu_workspaces_rename(SakaduWorkspaces *w, size_t i, const char *name);  // 겹치면 번호를 붙인다
bool sakadu_workspaces_set_color(SakaduWorkspaces *w, size_t i, const char *color);  // 빈 글자면 강조 색을 따른다
const char *sakadu_workspace_color_choice(size_t n);                             // 고를 수 있는 n번째 색 (없으면 null, 풀지 않는다)
bool sakadu_workspaces_move(SakaduWorkspaces *w, size_t from, size_t to);        // to는 옮긴 뒤의 자리
// 고른 아이콘: 설정 폴더에 넣어 둔 PNG 사본의 경로 (sakadu_string_free로 푼다. 없으면 null). 넣을 때 decode는 그 그림이 풀리는지 앱이 본다
char *sakadu_workspace_icon(const SakaduWorkspaces *w, size_t i);
bool sakadu_workspaces_set_icon(SakaduWorkspaces *w, size_t i, const char *src, bool (*decode)(const char *path), char **error);
bool sakadu_workspaces_reset_icon(SakaduWorkspaces *w, size_t i);
// 고를 수 있는 기본 아이콘 (Windows와 같은 목록, wsicon=에 이름만 적힌다). k번째의 이름을 돌려주고 name에 보이는 이름 (둘 다 sakadu_string_free),
// group_start에는 여기서 새 묶음이 시작하는지. 끝을 넘으면 null. 그림은 앱이 이름에 맞춰 그린다
char *sakadu_builtin_icon(size_t k, char **name, bool *group_start);
char *sakadu_workspace_builtin_icon(const SakaduWorkspaces *w, size_t i);         // 고르지 않았으면 null
char *sakadu_workspace_summary(const SakaduWorkspaces *w, size_t i);              // 한 줄 요약 "두 칸 · 리뉴얼" (Windows 목록 메뉴와 같은 말). sakadu_string_free로 푼다
bool sakadu_workspaces_set_builtin_icon(SakaduWorkspaces *w, size_t i, const char *id);
bool sakadu_workspace_split(const SakaduWorkspaces *w, size_t i, float *x, float *y);
/// i번 공간의 미리 보기 창: 열려 있는지와 고정한 파일 (없으면 NULL. sakadu_string_free로 푼다)
char *sakadu_workspace_preview(const SakaduWorkspaces *w, size_t i, bool *on);
bool sakadu_workspaces_remove(SakaduWorkspaces *w, size_t i);                    // 마지막 하나는 지우지 않는다
// 사이드바 설정 (세션 파일의 것, Windows와 같은 값). which: 0 폴더를 새 탭에서 열기, 1 이미 열린 탭으로 가기, 2 즐겨찾기·위치를 고정한 곳보다 위에,
// 3 미리 보기 카드, 4 시작 화면에 최근 위치 보이기, 5 폴더 따라가기, 6 Link 함께 보기,
// 7 좁은 칸을 옆으로 밀어 보기, 8 사이드바의 Link 구역 접기, 9 시작 화면의 기능 카드.
// 저장할 때 세션 파일에 적힌다. set은 바뀌었으면 true
bool sakadu_workspaces_side(const SakaduWorkspaces *w, uint32_t which);
bool sakadu_workspaces_set_side(SakaduWorkspaces *w, uint32_t which, bool on);
/* 세션의 고르는 화면 설정 (Windows와 같은 값): which 0 테마(0 시스템, 1 밝게, 2 어둡게), 1 날짜 꼴(0 오늘·어제 꼴, 1 2026-11-03 09:12 꼴),
   2 작업 공간 보기(0 레일, 1 목록, 2 회전판), 3 레일을 둘 변(0 왼쪽, 1 오른쪽, 2 위, 3 아래).
   세션 파일이 없거나 모르는 값이면 0. set은 바뀌었으면 true */
uint32_t sakadu_workspaces_look(const SakaduWorkspaces *w, uint32_t which);
/* 기본 보기 (Windows와 같은 defsort·defview): 정렬 값(아래 네 비트 기준, 위 네 비트 분류), 내림차순, 보기 번호
   (0 자세히, 1 큰 아이콘, 2 아주 큰 아이콘, 3 보통 아이콘, 4 작은 아이콘, 5 목록, 6 트리). 없으면 이름 오름차순·자세히.
   set은 바뀌었으면 true (칸은 그대로). apply_view는 모든 작업 공간에 저장된 칸에 걸고 바뀐 칸의 수를 돌려준다 */
void sakadu_workspaces_default_view(const SakaduWorkspaces *w, uint8_t *sort_key, bool *sort_desc, uint8_t *view);
bool sakadu_workspaces_set_default_view(SakaduWorkspaces *w, uint8_t sort_key, bool sort_desc, uint8_t view);
size_t sakadu_workspaces_apply_view(SakaduWorkspaces *w, uint8_t sort_key, bool sort_desc, uint8_t view);
bool sakadu_workspaces_set_look(SakaduWorkspaces *w, uint32_t which, uint32_t value);
char *sakadu_workspaces_accent(const SakaduWorkspaces *w);  // 설정의 강조 색 키 (세션의 accent, 없으면 "blue"). sakadu_string_free로 푼다
char *sakadu_workspaces_font(const SakaduWorkspaces *w);  // 설정의 글꼴 무리 이름 (세션의 font, 빈 글자면 기본 = 시스템 글꼴). sakadu_string_free로 푼다
bool sakadu_workspaces_set_font(SakaduWorkspaces *w, const char *name);  // 빈 글자는 기본. 바뀌었으면 true, 제어 문자·128자 넘는 이름은 false
bool sakadu_workspaces_set_places(SakaduWorkspaces *w, const char *const *keys, size_t count);
bool sakadu_workspaces_set_new_tab(SakaduWorkspaces *w, const char *path);
char *sakadu_workspaces_places(const SakaduWorkspaces *w);  // 세션의 늘 보일 곳 (places), 한 줄에 하나. sakadu_string_free로 푼다
// 사이드바 너비 (세션의 sidew, Windows와 같은 범위 210~420). 고친 적이 없으면(세션이 없거나 Windows의 기본 220 그대로면) 0.
// set은 범위로 묶어 넣고(숫자가 아니면 그대로) 바뀌었으면 true. 저장할 때 세션 파일에 적힌다
bool sakadu_workspaces_panel_open(const SakaduWorkspaces *w);
bool sakadu_workspaces_set_panel_open(SakaduWorkspaces *w, bool open);
float sakadu_workspaces_side_width(const SakaduWorkspaces *w);
bool sakadu_workspaces_set_side_width(SakaduWorkspaces *w, float width);
// 최근 위치 (세션 파일에 남는다): 다녀간 폴더를 맨 앞에 (같은 폴더는 한 번만, 20개까지). 맨 앞이 이미 그 폴더면 false
bool sakadu_workspaces_note_recent(SakaduWorkspaces *w, const char *path);
void sakadu_workspaces_forget_recent(SakaduWorkspaces *w, const char *path);
size_t sakadu_workspaces_clear_recent(SakaduWorkspaces *w);  // 최근 위치를 모두 지운다. 지운 수
SakaduRows *sakadu_workspaces_recent(const SakaduWorkspaces *w);  // 최근 것이 앞. sakadu_rows_free로 푼다
char *sakadu_workspaces_new_tab(const SakaduWorkspaces *w);  // 새 탭을 열 곳: "::start" 시작 화면, "::same" 같은 폴더, 또는 폴더. sakadu_string_free로 푼다
bool sakadu_workspaces_save(const SakaduWorkspaces *w, char **error);            // workspaces.txt + session.txt

// 확인용: 설정 폴더를 임시 폴더로 돌린다 (null이면 원래대로)
void sakadu_config_dir_testing(const char *dir);

// ── 이름 검색 ──
// 색인: 폴더 이름을 메모리에만 두고 FSEvents로 최신으로 둔다. 찾기·상태는 어느 줄에서나, 기다리기·풀기는 만든 줄에서.
typedef struct SakaduSearch SakaduSearch;
typedef struct SakaduFound SakaduFound;

// 색인이 바뀌었다 (다른 줄에서 불린다). sakadu_search_free가 돌아온 뒤로는 불리지 않는다
typedef void (*SakaduSearchChanged)(void *ctx);

typedef struct {
    bool ready;        // 처음 훑기를 마쳤다
    uint64_t entries;  // 색인에 든 이름 수
    uint64_t denied;   // 권한이 없어 읽지 못한 폴더 수
} SakaduSearchStatus;

typedef struct {
    const char *path;  // 전체 경로 (한글은 합친 꼴)
    uint32_t name_at;  // 경로에서 이름이 시작하는 바이트 자리
    bool is_dir;
} SakaduHit;

bool sakadu_search_wanted(void);    // 전에 검색을 쓴 적이 있다: 시작할 때 미리 훑어 둔다
void sakadu_search_remember(void);  // 검색을 처음 썼다고 적는다 (설정 창에서 끈 뒤에는 다시 켜지 않는다)
bool sakadu_search_set_wanted(bool on);  // 설정 창: 시작할 때 미리 훑을지를 적는다. 적지 못하면 false
// 설정 창의 찾을 곳 (search.txt): iCloud Drive, 더 찾을 폴더. 고치는 것은 적지 못했거나 바뀐 것이 없으면 false
bool sakadu_search_icloud(void);
bool sakadu_search_set_icloud(bool on);
SakaduRows *sakadu_search_folders(void);  // 줄마다 이름과 경로. sakadu_rows_free로 푼다
bool sakadu_search_folder_add(const char *path);
bool sakadu_search_folder_remove(const char *path);
// n이 0이면 앱의 범위(홈·응용 프로그램, 설정에서 더한 폴더), 아니면 roots만 훑는다
// roots를 줄 때는 맥이 접근을 묻는 폴더로 칠 것도 asking에 준다 (시험)
SakaduSearch *sakadu_search_start(const char *const *roots, size_t n, const char *const *asking, size_t n_asking, SakaduSearchChanged on_change, void *ctx);
size_t sakadu_search_root_count(const SakaduSearch *s);
const char *sakadu_search_root(const SakaduSearch *s, size_t i);
SakaduSearchStatus sakadu_search_status(const SakaduSearch *s);
SakaduRows *sakadu_search_denied(const SakaduSearch *s);  // 읽지 못한 폴더 가운데 맥이 접근을 묻는 것들. sakadu_rows_free로 푼다
bool sakadu_search_covers(const SakaduSearch *s, const char *dir);  // dir이 훑는 범위 안인가
bool sakadu_search_settle(const SakaduSearch *s, uint64_t ms);
// scope가 NULL이 아니면 그 폴더 아래만
// kind(sakadu_search_filters의 종류 번호)와 within_days(수정한 지 며칠 안. 0이면 언제든)로 거른다
SakaduFound *sakadu_search_find(const SakaduSearch *s, const char *text, const char *scope, size_t limit, uint32_t kind, uint32_t within_days);
// 거르기 메뉴의 줄들: 종류(kind 0, 번호는 순서대로 0부터)와 수정한 날짜(kind 1, path가 날 수). sakadu_rows_free로 푼다
SakaduRows *sakadu_search_filters(void);
// 걸러 보는 것을 한 줄로 ("그림 · 7일 안"). 거르지 않으면 빈 글자. sakadu_string_free로 푼다
char *sakadu_search_filter_label(uint32_t kind, uint32_t within_days);
size_t sakadu_found_count(const SakaduFound *f);
const SakaduHit *sakadu_found_hits(const SakaduFound *f);
uint64_t sakadu_found_total(const SakaduFound *f);
uint64_t sakadu_found_micros(const SakaduFound *f);
void sakadu_found_free(SakaduFound *f);
// 이름에서 검색어와 맞은 곳: out에 (시작, 길이)를 UTF-16 단위로 max개까지. 채운 수를 돌려준다
size_t sakadu_name_marks(const char *query, const char *name, uint32_t *out, size_t max);
void sakadu_search_free(SakaduSearch *s);

// ── 명령 메뉴 ──
// 이름이 친 글자에 맞는 정도: 0 앞부분, 1 가운데, 2 초성, 맞지 않으면 -1 (친 글자가 비면 0)
int32_t sakadu_cmd_score(const char *name, const char *typed);
// 이름에서 친 글자에 맞은 곳 (굵게 보일 곳): UTF-16 단위의 시작과 길이. 맞은 곳이 없으면 false. 이름은 합친 꼴(NFC)로 넘긴다
bool sakadu_cmd_match(const char *name, const char *typed, uint32_t *start, uint32_t *len);
bool sakadu_cmd_looks_like_path(const char *typed);  // /…, ~, ~/…, smb:// 같은 공유 주소

// ── 미리 보기 카드 ──
int32_t sakadu_card_kind(const char *ext);  // 점 없는 확장자: 1 그림, 2 글, 0 미리 볼 수 없다
// rects: 보이는 칸의 본문 자리 n개 (칸마다 왼쪽·위·오른쪽·아래, 위가 0). 놓인 칸의 번호를 돌려주고 out에 카드 자리 4개 값. 놓을 곳이 없으면 -1
// large면 크게 보기 (놓인 칸을 채운다)
intptr_t sakadu_card_place(const float *rects, size_t n, size_t active, bool large, float *out);

// ── 새 탭 시작 화면 (Windows와 같은 자리 계산: ui::start. 그리기는 앱이) ──

typedef struct { const char *name; const char *path; bool is_dir; } SakaduPlace;          // 고정한 것·Global 하나
typedef struct { const char *name; uint64_t free; uint64_t total; } SakaduStartDrive;     // 위치(디스크). 모르면 total 0
// kind 0 고정한 폴더(이 공간에 고정·즐겨찾기), 1 최근 위치, 3 위치(drive번 디스크), 4 기능 카드(drive번 기능. name은 제목, path는 설명). name·path는 시작 화면을 풀 때까지 빌려준다
typedef struct { uint32_t kind; size_t drive; SakaduRect rect; const char *name; const char *path; } SakaduStartItem;
typedef struct { const char *text; SakaduRect rect; } SakaduStartText;
typedef struct SakaduStart SakaduStart;
// area는 칸 안의 시작 화면 자리(위가 0), filter는 거르는 글자, scroll은 내린 만큼. sakadu_start_free로 푼다
SakaduStart *sakadu_start_layout(SakaduRect area, const char *filter, float scroll,
                                 const SakaduPlace *pins, size_t n_pins, const SakaduPlace *favs, size_t n_favs,
                                 const char *const *recent, size_t n_recent, const SakaduStartDrive *drives, size_t n_drives,
                                 const uint32_t *tips, size_t n_tips);  // tips: 권할 기능의 번호들 (앞의 몇 개만 놓인다)
size_t sakadu_start_count(const SakaduStart *s);
bool sakadu_start_item(const SakaduStart *s, size_t i, SakaduStartItem *out);
bool sakadu_start_text(const SakaduStart *s, uint32_t which, size_t i, SakaduStartText *out);  // which 0 구역 이름, 1 안내
float sakadu_start_frame(const SakaduStart *s, SakaduRect *title);  // 내용 전체 높이. title 높이 0이면 제목 없음
void sakadu_start_free(SakaduStart *s);
// 화살표 방향의 다음 항목: nav 0 ← 1 → 2 ↑ 3 ↓ 4 Home 5 End
size_t sakadu_start_neighbor(const SakaduRect *rects, size_t n, size_t from, uint32_t nav);
float sakadu_drive_used(uint64_t free, uint64_t total);  // 쓴 비율 0~1, 모르면 -1. 0.9를 넘으면 빨갛게

// 기능 카드 (ui::tips: '이런 것도 돼요'). 기능의 번호: 0 칸 나누기, 1 훑어보기, 2 검색, 3 작업 공간, 4 맨 위에 고정, 5 폴더 묶기
size_t sakadu_workspaces_tips(const SakaduWorkspaces *w, uint32_t *out, size_t cap);  // 아직 써 보지 않은 것들. 카드를 껐으면 0
bool sakadu_workspaces_tip_tried(SakaduWorkspaces *w, uint32_t tip);                  // 써 봤다고 적는다. 처음이면 true
// 켤 때: 이미 쓰고 있는 기능은 써 봤다고 적는다 (칸을 나눈 공간, 둘 이상의 공간, 맨 위에 고정한 것). 바뀌었으면 true
bool sakadu_workspaces_tips_infer(SakaduWorkspaces *w);
const SakaduIcon *sakadu_tip_art(uint32_t tip, uint32_t layer, float *line);          // layer 0 회색 선, 1 강조 색. line은 판(view)에서의 선 굵기. 풀지 않는다
typedef struct { SakaduRect art, title, desc, go; } SakaduTipParts;
SakaduTipParts sakadu_tip_parts(SakaduRect card);  // 카드 안의 자리: 그림, 제목, 설명, '해 보기' 단추
const char *sakadu_tip_go(void);                   // 단추 글자. 풀지 않는다

// ── 작업 공간 레일·회전판 (Windows와 같은 계산: ui::rail, ui::ws_carousel) ──
// 레일 띠: bounds의 그 변(0 왼쪽, 1 오른쪽, 2 위, 3 아래)에 붙은 두께 BAR_W의 띠. rest면 띠를 뺀 나머지
SakaduRect sakadu_rail_strip(SakaduRect bounds, uint8_t side, bool rest);
typedef struct {
    SakaduRect add;       // 새 공간(+)
    SakaduRect settings;  // 설정 단추 (has_settings일 때만)
    bool has_settings;
    size_t first, shown;  // 보이는 첫 공간의 번호와 보이는 수
} SakaduRail;
// spaces에 보이는 공간 아이콘의 자리를 차례로 cap개까지 적고, 보이는 수를 돌려준다
size_t sakadu_rail_geom(SakaduRect strip, uint8_t side, size_t n, size_t current, bool settings, SakaduRect *spaces, size_t cap, SakaduRail *out);
typedef struct {
    SakaduRect band;                       // 타일이 놓이는 띠 (밖은 잘라 그린다)
    SakaduRect prev, next;                 // ‹ › (has_arrows일 때만)
    bool has_arrows;
    SakaduRect name_button, name, chevron;
    size_t tiles, dots;                    // 모두의 수
} SakaduCarousel;
// 타일은 바깥 것부터 가운데 것 차례로 tiles(자리)·ids(공간 번호)에, 점은 공간 번호 차례로 dots에.
// shift: 미끄러지는 중이면 남은 거리 (오른쪽 공간으로 바꿨으면 1에서 0으로), reserve: 이름 줄 오른쪽 끝에 두는 단추의 폭
void sakadu_carousel_geom(SakaduRect area, size_t n, size_t current, float shift, float name_w, float reserve, SakaduRect *tiles, size_t *ids,
                          size_t tiles_cap, SakaduRect *dots, size_t dots_cap, SakaduCarousel *out);
int64_t sakadu_carousel_offset(size_t i, size_t current, size_t n);  // i번 공간이 지금 공간에서 몇 칸 (오른쪽이 +)

// ── 탭 끌기 ──
// 한 줄로 늘어선 탭을 끌 때 보일 자리. sizes: 각 너비 n개, origin: 첫 것의 자리, gap: 사이 간격.
// skip: 이 줄에서 끌어낸 것의 번호 (없으면 -1). drop이면 이 줄에 놓으려는 것 (카드 가운데 center, 너비 width만큼 빈다).
// targets에 각 자리의 시작 n개 (끌어낸 것은 NaN), end에 마지막 것 다음 자리. 놓을 자리(그 앞에 넣는다. 끝이면 n)를 돌려준다
size_t sakadu_strip_plan(const float *sizes, size_t n, float origin, float gap, intptr_t skip, bool drop, float center, float width, float *targets,
                         float *end);

// 확장자별 우클릭 메뉴 줄 (#179, Windows와 같은 파일 menus.txt). 줄 목록은 "확장자\t보일 이름\t찾을 이름\n" 줄들 (sakadu_string_free로 푼다)
char *sakadu_menus_list(void);                                       // 둔 줄 모두, 메뉴의 차례대로
char *sakadu_menus_for_files(const char *const *paths, size_t n);    // 고른 파일 모두에 둔 앱들 (폴더는 부르는 쪽이 뺀다)
char *sakadu_menus_ext_of(const char *path);                         // 확장자 (작은 글자, 점 없이). 없으면 NULL
// 두거나 빼고 저장한다. 1 두었다, 0 뺐다, -1 더 둘 수 없다(error에 알릴 말), -2 확장자·이름을 모른다, -3 저장하지 못했다(error에 까닭)
int32_t sakadu_menus_toggle(const char *ext, const char *name, const char *id, char **error);
bool sakadu_menus_move(size_t k, bool up, char **error);  // k번째 줄을 한 칸 위·아래로 옮겨 저장. 옮겼으면 true
bool sakadu_menus_remove(size_t k, char **error);         // k번째 줄을 빼고 저장. 뺐으면 true

// 탭 여러 개 고르기 (#159, Windows와 같은 규칙). 번호는 그 칸의 탭 차례, picked·closing은 작은 것부터.
// ⌘(add)·⇧(range)+클릭으로 새로 고른 탭 번호를 out(n개 자리)에 적고 그 수를 돌려준다 (지금 탭은 늘 든다)
size_t sakadu_tab_pick_click(size_t n, size_t active, const size_t *picked, size_t len, size_t t, bool add, bool range, size_t *out);
// closing을 닫은 뒤의 지금 탭 (남은 탭 차례의 번호). 남는 탭이 없으면 -1
intptr_t sakadu_tab_active_after_close(size_t n, size_t active, const size_t *closing, size_t len);
// picked를 원래 차례의 at 앞으로 한 덩어리로 옮긴 차례(옛 번호들)를 out(n개 자리)에 적는다
size_t sakadu_tab_moved_order(size_t n, const size_t *picked, size_t len, size_t at, size_t *out);

// ── 폴더 감시 ──
// 보는 폴더 바로 안에 항목이 생기거나 없어지거나 이름이 바뀌면 알린다 (kqueue). 하위 폴더 안의 일, 파일 내용만 바뀐 것은 오지 않는다.
typedef struct SakaduWatch SakaduWatch;

// 폴더 하나가 바뀌었다 (다른 줄에서 불린다). dir은 sakadu_watch_set으로 준 경로 그대로, 부르는 동안만 유효하다
typedef void (*SakaduWatchChanged)(void *ctx, const char *dir);

SakaduWatch *sakadu_watch_start(SakaduWatchChanged on_change, void *ctx);  // 시작하지 못하면 NULL
void sakadu_watch_set(const SakaduWatch *w, const char *const *dirs, size_t n);  // 감시할 폴더를 이것으로 맞춘다
void sakadu_watch_wait(const SakaduWatch *w, const char *dir, uint64_t ms);  // 감시가 걸리기를 기다린다 (뒷줄에서, 읽기 전에)
void sakadu_watch_free(SakaduWatch *w);  // 돌아온 뒤로는 알림이 오지 않는다

// ── 파일 작업 ──
// 창구가 작업을 실행하고 알릴 말·고를 이름과 되돌리기 기록을 정한다. 덮어쓰지 않고, 지우기는 휴지통으로만.
// 오래 걸릴 수 있다: 뒷줄 하나에서 한 번에 하나씩 부른다. 결과는 sakadu_outcome_free로 푼다
typedef struct SakaduDesk SakaduDesk;
typedef struct SakaduOutcome SakaduOutcome;

SakaduDesk *sakadu_desk_new(void);
void sakadu_desk_free(SakaduDesk *d);
// 여러 개를 하는 일(붙여넣기·끌어 놓기·복제)의 진행. 하고 있으면 true, 한 개수와 전체 개수를 적는다. 일하는 동안 다른 줄에서 불러도 된다
bool sakadu_desk_progress(const SakaduDesk *d, size_t *done, size_t *total);
bool sakadu_desk_progress_percent(const SakaduDesk *d);  // 지금 하는 일의 진행이 백분율인지 (압축하기·압축 풀기)
void sakadu_desk_cancel(const SakaduDesk *d);  // 지금 하는 일을 그만둔다 (하던 하나까지만 한다)
bool sakadu_desk_can_undo(const SakaduDesk *d);
uint64_t sakadu_desk_rev(const SakaduDesk *d);  // 되돌리기 기록의 판: 새 일을 기록하거나 되돌릴 때마다 는다
char *sakadu_desk_undo_name(const SakaduDesk *d);  // 다음에 되돌릴 일의 이름 (없으면 NULL). sakadu_string_free로 푼다
SakaduOutcome *sakadu_desk_new_folder(const SakaduDesk *d, const char *dir);
SakaduOutcome *sakadu_desk_rename(const SakaduDesk *d, const char *dir, const char *from, const char *to, uint64_t file_id, bool show_hidden);
// names: dir 안의 이름 n개, ids: 목록에서 본 파일 번호 n개
SakaduOutcome *sakadu_desk_trash(const SakaduDesk *d, const char *dir, const char *const *names, const uint64_t *ids, size_t n);
// dir 안의 n개 항목을 숨기거나(hide) 숨김을 푼다 (#191). show_hidden: 그 칸이 숨김 항목을 보이는지 (아니면 알림에 다시 보는 법)
SakaduOutcome *sakadu_desk_hide(const SakaduDesk *d, const char *dir, const char *const *names, const uint64_t *ids, size_t n, bool hide, bool show_hidden);
// paths: 전체 경로 n개, ids: 파일 번호 n개 (모르면 NULL). move면 옮기고, 아니면 복사한다
SakaduOutcome *sakadu_desk_paste(const SakaduDesk *d, const char *dir, const char *const *paths, const uint64_t *ids, size_t n, bool move_items);
// 끌어다 놓아 옮기기: 같은 디스크의 것은 옮기고 다른 디스크의 것은 복사만 한다 (원본은 그대로)
SakaduOutcome *sakadu_desk_drop(const SakaduDesk *d, const char *dir, const char *const *paths, const uint64_t *ids, size_t n);
// Link id의 파일 paths를 묶인 폴더 dirs에서만 보이게 옮긴다 (모두면 Link 폴더 바로 아래로). here는 지금 보는 묶인 폴더 (없으면 NULL)
SakaduOutcome *sakadu_desk_link_scope(const SakaduDesk *d, const char *id, const char *const *paths, size_t n, const char *const *dirs, size_t count, const char *here);
// dir 안의 n개 항목(이름, 번호)을 그 폴더에 복제한다 (번호를 붙인 이름으로: "사진 2")
SakaduOutcome *sakadu_desk_duplicate(const SakaduDesk *d, const char *dir, const char *const *names, const uint64_t *ids, size_t n);
// 압축하기: 전체 경로 n개를 zip 하나로. 모두 한 폴더에 있으면 그 폴더에, 아니면 보고 있는 폴더 dir에
SakaduOutcome *sakadu_desk_zip(const SakaduDesk *d, const char *dir, const char *const *paths, size_t n);
// 압축 풀기: 압축 파일 n개(전체 경로)를 저마다 있는 폴더에
SakaduOutcome *sakadu_desk_unzip(const SakaduDesk *d, const char *const *paths, size_t n);
SakaduOutcome *sakadu_desk_undo(const SakaduDesk *d);
char *sakadu_desk_redo_name(const SakaduDesk *d);  // 다음에 다시 실행할 일의 이름 (없으면 NULL). sakadu_string_free로 푼다
SakaduOutcome *sakadu_desk_redo(const SakaduDesk *d);  // 가장 나중에 되돌린 작업을 다시 한다
const char *sakadu_outcome_note(const SakaduOutcome *o);  // 알릴 말 (없으면 NULL)
bool sakadu_outcome_failed(const SakaduOutcome *o);  // 하지 못한 것이 있다: 알림을 닫을 때까지 남긴다
bool sakadu_outcome_links_changed(const SakaduOutcome *o);  // Link의 경로가 바뀌어 다른 칸도 갱신한다
size_t sakadu_outcome_select_count(const SakaduOutcome *o);
const char *sakadu_outcome_select(const SakaduOutcome *o, size_t i);  // 다시 읽은 뒤 고를 이름
const char *sakadu_outcome_rename(const SakaduOutcome *o);  // 다시 읽은 뒤 이름 고치기를 시작할 이름 (없으면 NULL)
void sakadu_outcome_free(SakaduOutcome *o);
size_t sakadu_stem_units(const char *name, bool is_dir);  // 이름을 고칠 때 미리 골라 둘 앞부분 (UTF-16 단위)
void sakadu_jobs_testing(void);  // 시험 모드: 가짜 휴지통, 임시 폴더 밖은 멈춤 (--selftest만)

// ── 사이드바 폴더 트리 (공용 sakadu::side_tree. Windows와 같은 규칙) ──
// 뿌리는 경로로 넘긴다: NULL이면 '이 Mac', 아니면 늘 보이는 곳의 경로. 펼침과 읽은 것은 앱이 켜 있는 동안만 둔다
typedef struct SakaduTree SakaduTree;
typedef struct SakaduTreeKids SakaduTreeKids;
typedef struct {
    int32_t root;  // -1 이 Mac, 아니면 sakadu_tree_rebuild에 넘긴 늘 보이는 곳의 차례
    const char *path;
    const char *name;
    uint32_t depth;  // 뿌리 바로 아래가 1
    int32_t icon;  // 이 Mac 아래 디스크 줄이면 넘긴 디스크의 차례, 아니면 -1
    uint8_t twisty;  // 0 하위 폴더 없음, 1 접힘, 2 펼침
    uint8_t note;  // 0 폴더, 1 읽는 중, 2 열 수 없음 (안내 줄. path는 그 부모, name은 보일 말)
} SakaduTreeRow;
SakaduTree *sakadu_tree_new(void);
void sakadu_tree_free(SakaduTree *t);
bool sakadu_tree_set_open(SakaduTree *t, const char *root, const char *path, bool open);  // path NULL은 뿌리 줄 자신. true면 뒷줄에서 읽는다
uint8_t sakadu_tree_root_twisty(const SakaduTree *t, const char *root, bool show_hidden, const char *keep);
size_t sakadu_tree_rebuild(SakaduTree *t, const char *const *disk_names, const char *const *disk_paths, size_t nd, const char *const *places, size_t np, bool show_hidden, const char *keep);
const SakaduTreeRow *sakadu_tree_rows(const SakaduTree *t);  // 다음 rebuild까지 유효하다
SakaduTreeKids *sakadu_tree_read(const char *path);  // 디스크를 읽는다: 뒷줄에서
void sakadu_tree_finish(SakaduTree *t, const char *path, SakaduTreeKids *kids);  // kids를 받아 푼다
bool sakadu_tree_observe(SakaduTree *t, const SakaduListing *l);  // 칸이 읽은 목록으로 고친다. 바뀌었으면 true
SakaduRows *sakadu_tree_follow(SakaduTree *t, const char *const *places, size_t np, const char *const *disk_paths, size_t nd, const char *dir, int32_t *root_out);  // 지금 폴더까지 펼친다. 읽을 경로들 (없으면 NULL)

// ── 새 버전 (공용 sakadu::update. Windows와 같은 규칙과 말) ──
// 인터넷에 묻고 받는 일과 앱을 바꿔 넣는 일은 Updater.swift가 한다. 돌려준 글(char *)은 sakadu_string_free로 푼다
typedef struct {
    uint32_t major, minor, patch;
} SakaduVersion;

typedef struct {
    uint64_t first_secs, every_secs;  // 켠 뒤 처음 물을 때까지, 다시 묻는 간격
    uint64_t back_secs;               // 앱에 돌아왔을 때 마지막으로 물은 지 이만큼 지났으면 바로 묻는다
    uint64_t max_zip;                 // 이보다 크면 받지 않는다 (바이트)
    bool test;                        // 이 맥 안의 시험용 서버를 쓴다 (SAKADU_UPDATE_BASE)
} SakaduUpdateRules;

typedef struct {
    uint8_t kind;     // 1 새 버전이 있다, 2 받는 중, 3 바꾸는 중, 4 하지 못했다
    uint8_t percent;  // 받는 중일 때 0~100
    SakaduVersion version;  // 새 버전이 있을 때
} SakaduUpdateStage;

typedef struct {
    SakaduRect chip, text, close;  // close 폭 0은 닫기 단추가 없는 것
    bool short_text;
} SakaduUpdateChip;

SakaduUpdateRules sakadu_update_rules(void);
char *sakadu_update_latest_url(void);  // 최신 릴리스로 넘겨주는 주소
char *sakadu_update_user_agent(void);
bool sakadu_update_newer(const char *url, SakaduVersion *out);  // 넘겨준 주소의 버전이 지금보다 새것인지
bool sakadu_update_is_release(const char *url);  // 넘겨준 주소에서 버전을 읽을 수 있는지
char *sakadu_update_version_text(SakaduVersion v);
char *sakadu_update_zip_url(SakaduVersion v);
char *sakadu_update_sum_url(SakaduVersion v);
char *sakadu_update_sum(const char *text, SakaduVersion v);  // 검사값 파일의 내용에서 그 압축 파일의 검사값. 없으면 NULL
uint8_t sakadu_update_percent(uint64_t got, uint64_t total);
bool sakadu_update_check(void);  // 확인하고 알릴지 (update.txt)
bool sakadu_update_set_check(bool on);
bool sakadu_update_may_tell(SakaduVersion v);
bool sakadu_update_put_off(SakaduVersion v);  // 하루 동안 알리지 않는다
char *sakadu_update_text(SakaduUpdateStage stage, bool short_text);
char *sakadu_update_tip(SakaduUpdateStage stage);  // 누를 수 없는 단계면 NULL
char *sakadu_update_note(uint8_t which);  // 0 받지 못함, 1 온전하지 않음, 2 쓸 수 없음, 3 하던 작업, 4 옮긴 뒤 다시, 5 macOS가 예전 판, 6 내일 다시 알리기, 7 직접 다시 켜기
char *sakadu_update_by_hand_text(uint8_t state);  // 설정의 '지금 확인': 0 누르기 전, 1 묻는 중, 2 최신, 3 묻지 못함
void sakadu_update_by_hand_log(uint8_t state);
void sakadu_update_log(SakaduUpdateStage stage);
bool sakadu_update_chip(float left, SakaduRect layout, float full, float short_w, bool closable, SakaduUpdateChip *out);  // 둘 자리가 없으면 false

#ifdef __cplusplus
}
#endif

#endif
