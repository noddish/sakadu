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
char *sakadu_link_create(const char *name, const char *parent, const char *const *members, size_t count, char **error);
bool sakadu_link_remove(const char *id, char **error); // 연결만 끊고 폴더와 파일은 둔다

#ifdef __cplusplus
}
#endif
#endif
