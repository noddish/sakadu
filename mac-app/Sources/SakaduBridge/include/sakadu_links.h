#ifndef SAKADU_LINKS_H
#define SAKADU_LINKS_H

#include <stdbool.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

// Link 기록. 문자열과 구성 폴더 배열은 sakadu_links_free 전까지만 유효하다.
// available이 거짓이면 연결만 끊을 수 있다. 열기 직전에는 id로 다시 확인한다.
typedef struct SakaduLinks SakaduLinks;
typedef struct {
    const char *name, *path, *id;
    const char *const *members;
    size_t count;
    bool available;
} SakaduLink;

SakaduLinks *sakadu_links(const char *member); // NULL이면 모든 Link
size_t sakadu_links_count(const SakaduLinks *links);
const SakaduLink *sakadu_link_at(const SakaduLinks *links, size_t i);
void sakadu_links_free(SakaduLinks *links);
bool sakadu_link_valid(const char *id);

// 새 Link 폴더 경로 또는 NULL을 돌려준다. 경로와 오류 글은 sakadu_string_free로 푼다.
// marked면 연결할 폴더로 표시한 폴더와 이어 만든다. 만들면 구성 폴더의 표시를 푼다.
char *sakadu_link_create(const char *name, const char *parent, const char *const *members, size_t count, bool marked, char **error);
bool sakadu_link_remove(const char *id, char **error); // 연결만 끊고 폴더와 파일은 둔다

// 우클릭 'Link' 하위 메뉴의 줄 (Windows와 같은 줄과 말). 디스크에 묻지 않는다.
// kind: 0 고른 폴더로 새 Link, 1 연결할 폴더로 표시, 2 표시 풀기, 3 표시한 폴더와 새 Link, 4 구분선, 5 있는 Link에 더하기.
// count는 만들기 줄의 구성 폴더 수, id는 더하기 줄의 Link (sakadu_link_add에 넘긴다). 글은 sakadu_link_lines_free 전까지 유효하다.
typedef struct SakaduLinkLines SakaduLinkLines;
typedef struct {
    unsigned char kind;
    const char *label, *id;
    size_t count;
    bool checked, enabled;
} SakaduLinkLine;

SakaduLinkLines *sakadu_link_lines(const char *const *targets, size_t n, bool siblings);
size_t sakadu_link_lines_count(const SakaduLinkLines *lines);
const SakaduLinkLine *sakadu_link_line_at(const SakaduLinkLines *lines, size_t i);
void sakadu_link_lines_free(SakaduLinkLines *lines);

// 알림 글 또는 NULL(error에 까닭)을 돌려준다. 둘 다 sakadu_string_free로 푼다. 표시는 앱이 켜져 있는 동안만 남는다.
char *sakadu_link_mark(const char *const *targets, size_t n, bool on, char **error);
char *sakadu_link_add(const char *id, const char *const *targets, size_t n, char **error); // 더하면 그 폴더의 표시를 푼다

// 설정의 Link 쪽 (Windows 설정 › Link와 같은 일). 알림 글 또는 NULL(error에 까닭), 둘 다 sakadu_string_free로 푼다.
char *sakadu_link_rename(const char *id, const char *name, char **error); // 기록의 이름만. 폴더 이름은 그대로
char *sakadu_link_remove_member(const char *id, const char *member, char **error); // 마지막 하나는 빼지 않는다
char *sakadu_link_marks(void); // 표시한 폴더, 줄마다 하나
void sakadu_link_marks_clear(void);
bool sakadu_link_has_prev(void);
char *sakadu_link_undo(char **error); // 바로 전 기록으로. 한 번 더 하면 돌아온다
char *sakadu_link_relocate(const char *id, const char *folder, char **error); // 찾을 수 없는 Link 폴더를 옮긴 곳으로 다시 잇는다

#ifdef __cplusplus
}
#endif
#endif
