# 임시: 맥 앱을 여러 크기와 긴 이름으로 찍는다
set -uo pipefail
sed -i '' 's/@Published var page = SettingsPage.general/@Published var page = SettingsPage(rawValue: ProcessInfo.processInfo.environment["SHOT_PAGE"] ?? "") ?? .general/' mac-app/Sources/Sakadu/Settings.swift
mac-app/scripts/build.sh debug >build.log 2>&1 || { tail -40 build.log; exit 1; }
APP=target/mac-app/debug/Sakadu.app/Contents/MacOS/Sakadu
mkdir -p shots; T=/tmp/layout; W=$T/업무; Q="$W/2026 4분기"; L="$W/해외 협력사 공동 프로젝트 최종 보고서 및 별첨 자료 모음"
DE="Quartalsabschlussbericht Unternehmenskommunikation"
mkdir -p "$Q/디자인 시안" "$Q/회의자료" "$L" "$W/견적서" "$W/계약서" "$W/리뉴얼" "$W/문서" "$W/많은 파일" $T/link1 $T/link2
for f in 4분기_사업계획.pptx 매출_분석_10월.xlsx 예산.csv 제주살이_휴가.docx 주간보고_11월.docx 출장비_정산.xlsx 회의록_11월.md "해외 협력사 공동 프로젝트 최종 보고서 및 별첨 자료 모음 (검토 완료, 대표님 확인 요청)_v12_final.xlsx" Quartalsabschlussbericht_Unternehmenskommunikation_2026.docx; do head -c 34567 /dev/zero > "$Q/$f"; done
echo x > "$T/link1/공동 견적.xlsx"; echo x > "$T/link2/일정.md"; echo x > "$W/견적서/a.txt"
body() { # layout, 칸들
  printf 'maximized=0\nlayout=%s\nsplit=0.5,0.5\nactive=0\nhidden=0\npreview=0\nautopreview=1\nautocard=1\nnewtab2=::start\nside=main\nsidew=220\ntheme=light\naccent=orange\nfont=\nzoom=100\ndates=full\nrail=left\nspaces=carousel\nsidenewtab=1\nreusetab=1\nplaces=\nwidecols=1\nsidefirst=common\ntreefollow=0\nstartrecent=1\nlinkzones=1\ntips=1\ntried=\nrecent=%s\nrecent=%s\n' "$1" "$L" "$Q"; shift
  for p in "$@"; do printf 'pane=active:%s;cols:140,130,84;sort:0,0;view:0\n' "${p%%|*}"; IFS='|' read -ra t <<<"${p#*|}"; for x in "${t[@]}"; do echo "tab=$x"; done; done
}
conf() { C=$T/conf-$1; mkdir -p "$C"; shift
  { echo "sakadu-session 1"; echo "ws=해외 협력사 공동 프로젝트 최종 보고서 및 별첨 자료 모음"; body "$@"; } > "$C/session.txt"
  { echo "sakadu-workspaces 1"; echo current=0; echo "workspace=해외 협력사 공동 프로젝트 최종 보고서 및 별첨 자료 모음"; echo wscolor=orange; echo wsicon=team
    printf 'wspin=dir\t%s\t%s\nwspin=dir\t계약서\t%s\nwspin=dir\t리뉴얼\t%s\n' "$DE" "$W/견적서" "$W/계약서" "$W/리뉴얼"; body "$@"; echo workspace=집; echo wscolor=blue; body "$@"; } > "$C/workspaces.txt"
  printf 'sakadu-favorites 2\nitem\t%s\t%s\tdir\nitem\t많은 파일\t%s\tdir\ngroup\t해외 협력사 공동 프로젝트 최종 보고서\topen\nitem\t견적서 %s\t%s\tdir\n' "$DE" "$W/문서" "$W/많은 파일" "$DE" "$W/견적서" > "$C/favorites.txt"
  printf 'sakadu-spaces 1\nspace=해외 협력사 공동 프로젝트 최종 보고서 및 별첨 자료 모음\nfolder=%s\nmember=%s\nmember=%s\nspace=%s\nfolder=%s\nmember=%s\nmember=%s\nmember=%s\n' $T/link1 "$W/견적서" "$W/계약서" "$DE" $T/link2 "$Q" "$W/리뉴얼" "$W/문서" > "$C/spaces.txt"
}
size() { defaults write io.github.noddish.sakadu "NSWindow Frame sakadu.main" "20 60 $1 $2 0 0 1920 1055 "; }
shot() { n=$1; shift; for m in --real ""; do ( "$APP" --snapshot "shots/$n.png" $m "$@" -ApplePersistenceIgnoreState YES 2>"shots/$n$m.log" & p=$!; ( sleep 25; kill $p 2>/dev/null ) & wait $p ) && [ -s "shots/$n.png" ] && break; done; }
conf one 0 "0|$Q|$W"; conf two 1 "0|$Q|$W" "0|$W/견적서"; conf start 0 "0|::start"; conf tabs 0 "3|$Q|$W|$W/문서|$L|$W/견적서|$W/계약서|$W/리뉴얼|::start|$W/많은 파일|/Applications"
for s in "min 720 420" "big 1200 780"; do set -- $s; size $2 $3
  for c in one two start tabs; do shot "$1-$c" --config $T/conf-$c; done
  shot "$1-cmd" --config $T/conf-one --commands ""
done
size 720 420; shot min-pane --config $T/conf-one --preview-pane
size 1200 780
for p in 일반 사이드바 "작업 공간" 링크 찾기; do SHOT_PAGE="$p" shot "set-$p" --config $T/conf-one --settings; done
ls -la shots
# 다시 찍기 2
