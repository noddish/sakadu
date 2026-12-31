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
    ptrdiff_t here;   // 물어본 폴더가 members에서 몇 번째인지. 모두를 물었거나 Link 폴더를 물었으면 -1
    size_t unseen;    // 어느 폴더에도 보이지 않는 항목 수. 모두를 물었을 때만 센다
} SakaduLink;

SakaduLinks *sakadu_links(const char *member); // NULL이면 모든 Link
SakaduLinks *sakadu_links_of_folder(const char *folder); // folder가 Link 폴더인 Link
bool sakadu_link_auto_read(const char *folder, const char *member); // Link 폴더를 열 때 member를 저절로 읽어도 되는지 (다른 서버면 false). 서버에 묻지 않는다
char *sakadu_link_unseen_folder(const char *id); // 어디에도 안 보이는 항목이 있는 폴더. 없으면 NULL. sakadu_string_free로 푼다
size_t sakadu_links_count(const SakaduLinks *links);
const SakaduLink *sakadu_link_at(const SakaduLinks *links, size_t i);
void sakadu_links_free(SakaduLinks *links);
bool sakadu_link_valid(const char *id);

// 새 Link 폴더 경로 또는 NULL을 돌려준다. 경로와 오류 글은 sakadu_string_free로 푼다.
// marked면 연결할 폴더로 표시한 폴더와 이어 만든다. 만들면 구성 폴더의 표시를 푼다.
char *sakadu_link_create(const char *name, const char *parent, const char *const *members, size_t count, bool marked, char **error);
// 모아 두는 폴더 home(홈 폴더의 LINK)에 번호로 바로 만든다. 나머지는 위와 같다. 둘 곳을 골라야 하면 NULL이고 error도 NULL이다.
char *sakadu_link_create_home(const char *name, const char *home, const char *const *members, size_t count, bool marked, char **error);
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

// '함께 볼 폴더' 하위 메뉴: 고른 Link 파일을 어느 묶인 폴더에서 볼지 (Windows와 같은 줄과 말). 디스크에 묻지 않는다.
// 고를 것이 없으면 NULL. here는 지금 보는 묶인 폴더 (sakadu_link_at의 members 그대로, Link 폴더를 직접 열었으면 NULL).
// kind: 0 모두, 1 그 폴더들에서만, 2 여럿 고르기. dirs는 그 줄을 고르면 함께 볼 폴더들 (줄바꿈으로 나눈다).
// 고른 폴더들은 sakadu_desk_link_scope에 넘긴다. 글은 sakadu_scope_menu_free 전까지 유효하다.
typedef struct SakaduScopeMenu SakaduScopeMenu;
typedef struct {
    unsigned char kind;
    const char *label, *dirs;
    bool checked;
} SakaduScopeLine;

SakaduScopeMenu *sakadu_link_scope_menu(const char *const *paths, size_t n, const char *here);
const SakaduScopeLine *sakadu_scope_menu_line(const SakaduScopeMenu *menu, size_t i); // 넘으면 NULL
const char *sakadu_scope_menu_text(const SakaduScopeMenu *menu, unsigned char which); // 0 Link의 id, 1 묶인 폴더들, 2 그 짧은 이름 (줄바꿈으로 나눈다)
ptrdiff_t sakadu_scope_menu_here(const SakaduScopeMenu *menu); // 지금 폴더가 묶인 폴더들에서 몇 번째인지, 아니면 -1
void sakadu_scope_menu_free(SakaduScopeMenu *menu);
// 끌고 있는 파일을 묶인 폴더 here의 Link 구역에 놓으면: 0 보통 놓기, 1 이미 보여 할 일이 없다, 2 모두가 보게 넓힌다
unsigned char sakadu_link_drop_within(const char *id, const char *const *paths, size_t n, const char *here);

// 설정의 Link 쪽 (Windows 설정 › Link와 같은 일). 알림 글 또는 NULL(error에 까닭), 둘 다 sakadu_string_free로 푼다.
char *sakadu_link_rename(const char *id, const char *name, char **error); // 기록의 이름만. 폴더 이름은 그대로
char *sakadu_link_remove_member(const char *id, const char *member, char **error); // 마지막 하나는 빼지 않는다
char *sakadu_link_marks(void); // 표시한 폴더, 줄마다 하나
void sakadu_link_marks_clear(void);
bool sakadu_link_has_prev(void);
char *sakadu_link_undo(char **error); // 바로 전 기록으로. 한 번 더 하면 돌아온다
// 링크 그림판: 위쪽 '폴더' 판에 놓을 폴더들 (줄마다 하나. kept는 보이던 것, near는 가까이 둘 것. 표시한 폴더는 늘 들어간다).
// 끌고 있는 dir을 folder나 id의 링크(folder가 NULL일 때)에 놓으면: 0 없음, 1 새 링크, 2 더하기, 3 이미 이어져 있음, 4 이을 수 없음 (3·4는 text에 알릴 말)
char *sakadu_link_board_tray(const char *const *kept, size_t k, const char *const *near, size_t n);
unsigned char sakadu_link_board_drop(const char *dir, const char *folder, const char *id, char **text);
char *sakadu_link_relocate(const char *id, const char *folder, char **error); // 찾을 수 없는 Link 폴더를 옮긴 곳으로 다시 잇는다

#ifdef __cplusplus
}
#endif
#endif
