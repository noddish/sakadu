"""Git이 추적하는 소스에서 연속으로 같은 줄이 나오는 위치를 찾는다 (Python 3.9 이상)."""

import argparse
import itertools
import re
import subprocess
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HASH_COMMENTS = {".py", ".sh", ".yml", ".ps1"}
SUFFIXES = HASH_COMMENTS | {".rs", ".swift", ".c", ".h", ".js", ".html", ".css"}
MIN_LINES = 6


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT).decode("utf-8")


def sources(revision):
    if revision:
        commit = git("rev-parse", "--verify", "--end-of-options", revision + "^{commit}").strip()
        files = git("ls-tree", "-r", "-z", "--name-only", commit)
    else:
        files = git("ls-files", "-z")
    for name in files.split("\0"):
        path = ROOT / name
        if path.suffix not in SUFFIXES:
            continue
        if revision:
            text = git("show", f"{commit}:{name}")
        elif path.is_file():
            text = path.read_text(encoding="utf-8")
        else:
            continue
        yield name, text.splitlines()


def meaningful(name, lines):
    comments = ("#",) if Path(name).suffix in HASH_COMMENTS else ("//", "/*", "* ", "<!--")
    for number, line in enumerate(lines, 1):
        text = line.strip()
        if not text.startswith(comments) and re.search(r"\w", text):
            yield number, text


def duplicates(rows):
    windows = defaultdict(list)
    for name, lines in rows.items():
        for i in range(len(lines) - MIN_LINES + 1):
            key = tuple(text for _, text in lines[i:i + MIN_LINES])
            windows[key].append((name, i))

    for matches in windows.values():
        for (first, i), (second, j) in itertools.combinations(matches, 2):
            a, b = rows[first], rows[second]
            # 앞에서 이미 세었거나 같은 파일에서 서로 겹치는 구간은 제외한다.
            if i and j and a[i - 1][1] == b[j - 1][1]:
                continue
            end = min(len(a) - i, len(b) - j)
            if first == second:
                end = min(end, j - i)
            if end < MIN_LINES:
                continue
            n = MIN_LINES
            while n < end and a[i + n][1] == b[j + n][1]:
                n += 1
            yield n, first, a[i][0], second, b[j][0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision", nargs="?", help="비워 두면 현재 작업 파일을 검사한다")
    rows = {}
    total = 0
    for name, lines in sources(parser.parse_args().revision):
        total += len(lines)
        rows[name] = list(meaningful(name, lines))
    pairs = sorted(duplicates(rows), reverse=True)
    print(f"{len(rows)}개 파일, {total:,}줄, {len(pairs)}쌍")
    for count, first, left, second, right in pairs:
        print(f"{count:3}  {first}:{left}  {second}:{right}")


if __name__ == "__main__":
    main()
