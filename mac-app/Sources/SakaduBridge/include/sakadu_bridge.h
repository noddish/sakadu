// 사카두 맥 앱과 Rust 공용 코드 사이의 C 연결부 (mac-app/bridge/src/lib.rs와 짝).
// 글자는 UTF-8, 끝에 NUL. Rust가 돌려준 것은 같은 이름의 *_free로 돌려준다.
// 빌린 포인터(이름, 배열)는 그 묶음을 풀거나 다시 정렬하기 전까지만 쓴다.
#ifndef SAKADU_BRIDGE_H
#define SAKADU_BRIDGE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// ── 판 ──
const char *sakadu_core_version(void);
void sakadu_string_free(char *s);

// ── 폴더 읽기 ──
#define SAKADU_ENTRY_DIR 1u
#define SAKADU_ENTRY_HIDDEN 2u

// 정렬 열: 0 이름, 1 고친 날짜, 2 종류(확장자), 3 크기. 폴더는 늘 위
typedef struct SakaduEntry {
    const char *name;   // 디스크에 적힌 이름 그대로
    uint64_t size;      // 바이트 (폴더는 0)
    int64_t modified;   // 유닉스 초 (모르면 0)
    uint64_t file_id;   // inode (모르면 0)
    uint32_t flags;     // SAKADU_ENTRY_*
} SakaduEntry;

typedef struct SakaduListing SakaduListing;

// 오래 걸릴 수 있다: 메인 줄이 아닌 곳에서 부른다. 실패하면 NULL, error에 까닭 (sakadu_string_free)
SakaduListing *sakadu_list_dir(const char *path, bool show_hidden, uint8_t sort_key, bool sort_desc, char **error);
void sakadu_listing_sort(SakaduListing *l, uint8_t sort_key, bool sort_desc);
size_t sakadu_listing_count(const SakaduListing *l);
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

// ── 즐겨찾기 ──
SakaduRows *sakadu_favorites_load(void);

// ── 작업 공간 ──
typedef struct SakaduWorkspaces SakaduWorkspaces;

SakaduWorkspaces *sakadu_workspaces_load(void);
size_t sakadu_workspaces_count(const SakaduWorkspaces *w);
intptr_t sakadu_workspaces_current(const SakaduWorkspaces *w);  // 비었으면 -1
const char *sakadu_workspace_name(const SakaduWorkspaces *w, size_t i);
const char *sakadu_workspace_color(const SakaduWorkspaces *w, size_t i);
SakaduRows *sakadu_workspace_pins(const SakaduWorkspaces *w, size_t i);
SakaduRows *sakadu_workspace_tabs(const SakaduWorkspaces *w, size_t i, size_t *active);
void sakadu_workspaces_free(SakaduWorkspaces *w);

#ifdef __cplusplus
}
#endif

#endif
