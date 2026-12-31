import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// 찾을 곳을 읽고 쓰는 길 (앱은 search.txt, 시험은 가짜). 고치는 것은 적지 못하면 false
struct SearchPlaces {
    var icloud: () -> Bool
    var setICloud: (Bool) -> Bool
    var folders: () -> [String]
    var add: (String) -> Bool
    var remove: (String) -> Bool
    /// 더할 폴더를 고르게 한다 (맥의 열기 창)
    var pick: @MainActor () -> [String] = SearchPlaces.openPanel

    static let disk = SearchPlaces(
        icloud: { SearchIndex.icloud }, setICloud: { SearchIndex.setICloud($0) },
        folders: { SearchIndex.folders }, add: { SearchIndex.addFolder($0) }, remove: { SearchIndex.removeFolder($0) })

    @MainActor static func openPanel() -> [String] {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = true
        panel.prompt = "더하기"
        return panel.runModal() == .OK ? panel.urls.map(\.path) : []
    }
}

/// 사이드바 설정을 읽고 고치는 길 (앱은 메인 창. 세션 파일의 것, Windows와 같은 값). 없으면(nil) 설정 창에 구역을 두지 않는다
struct SideDesk {
    var get: (WorkspaceStore.Side) -> Bool
    var set: (WorkspaceStore.Side, Bool) -> Void
    /// 고르는 화면 설정: 테마, 날짜 꼴 (번호는 WorkspaceStore.Look)
    var look: (WorkspaceStore.Look) -> Int = { _ in 0 }
    var setLook: (WorkspaceStore.Look, Int) -> Void = { _, _ in }
    /// 글꼴 무리 이름 (세션의 font, 빈 글자면 기본 = 시스템 글꼴)
    var font: () -> String = { "" }
    var setFont: (String) -> Void = { _ in }
    var newTabPlace: () -> String = { PaneTab.startPath }
    var setNewTabPlace: (String) -> Void = { _ in }
    var places: () -> [String] = { [] }
    var setPlaces: ([String]) -> Void = { _ in }
    /// 미리 보기 창은 지금 Workspace에만 적용한다
    var previewOpen: () -> Bool = { false }
    var setPreviewOpen: (Bool) -> Void = { _ in }
    /// 기본 보기 (#177): 읽기, 바꾸기(칸은 그대로), 모든 칸에 적용(메인 창이 먼저 묻는다)
    var defaultView: () -> PaneLook = { PaneLook() }
    var setDefaultView: (PaneLook) -> Void = { _ in }
    var applyDefaultView: () -> Void = {}
    /// 남은 최근 위치 수, 모두 지우기 (Windows 설정 › 일반 › 최근 위치 비우기)
    var recentCount: () -> Int = { 0 }
    var clearRecent: () -> Void = {}
    /// 폴더를 메인 창의 새 탭에 연다 (설정 › 링크의 열기)
    var openFolder: (String) -> Void = { _ in }
    /// 설정 › 링크의 폴더 판에 둘 만한 폴더들: 열어 둔 탭, 고정한 곳, 즐겨찾기, 지금 보는 폴더 안의 폴더
    var linkFolders: () -> [String] = { [] }
}

/// 작업 공간 목록을 읽고 고치는 길 (앱은 메인 창, 시험은 가짜). 고치는 것은 바뀌었으면 true
struct WorkspaceDesk {
    var list: () -> [WorkspaceInfo]
    var current: () -> Int
    /// i번 공간의 색 (빈 글자면 강조 색을 따른다)
    var setColor: (Int, String) -> Bool
    /// 공간 from을 자리 to로 (to는 옮긴 뒤의 자리)
    var move: (Int, Int) -> Bool
    /// i번 공간의 아이콘을 그 PNG 파일로. 넣지 못했으면 알릴 말
    var setIcon: (Int, String) -> String? = { _, _ in nil }
    /// i번 공간을 기본 그림으로
    var resetIcon: (Int) -> Bool = { _ in false }
    /// i번 공간의 아이콘을 기본 아이콘(그 이름)으로
    var setBuiltin: (Int, String) -> Bool = { _, _ in false }
    /// 아이콘으로 쓸 그림을 고르게 한다 (맥의 열기 창). 그만두면 nil
    var pickIcon: @MainActor () -> String? = WorkspaceDesk.openPanel

    static let none = WorkspaceDesk(list: { [] }, current: { 0 }, setColor: { _, _ in false }, move: { _, _ in false })

    @MainActor static func openPanel() -> String? {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.allowedContentTypes = [.png]
        panel.prompt = "고르기"
        return panel.runModal() == .OK ? panel.url?.path : nil
    }

    /// 고를 수 있는 색과 그 이름 (순서는 공용 코드). 맨 앞은 강조 색 따르기
    static var colors: [(key: String, name: String)] {
        let names = ["blue": "파랑", "purple": "보라", "orange": "주황", "green": "초록", "pink": "분홍", "teal": "청록"]
        return [("", "강조 색")] + WorkspaceStore.colorChoices.map { ($0, names[$0] ?? $0) }
    }
}

/// 설정 창의 값. 읽고 쓰는 길은 밖에서 준다 (앱은 search.txt, 시험은 가짜)
@MainActor final class SettingsModel: ObservableObject {
    /// 앱을 켤 때 파일 이름을 미리 모아 둘지 (찾기 색인)
    @Published var indexAtStartup: Bool {
        didSet {
            guard indexAtStartup != oldValue, !reverting else { return }
            if save(indexAtStartup) {
                failed = false
                onChange(indexAtStartup)
            } else {
                // 적지 못했다: 스위치를 되돌리고 알린다
                failed = true
                reverting = true
                indexAtStartup = oldValue
                reverting = false
            }
        }
    }
    /// iCloud Drive도 찾을지
    @Published var icloud: Bool {
        didSet {
            guard icloud != oldValue, !reverting else { return }
            if places.setICloud(icloud) {
                failed = false
                onPlaces()
            } else {
                failed = true
                reverting = true
                icloud = oldValue
                reverting = false
            }
        }
    }
    /// 더 찾을 폴더 (외장 디스크·NAS의 폴더 따위)
    @Published private(set) var folders: [String]
    @Published private(set) var failed = false
    private var reverting = false
    private let save: (Bool) -> Bool
    private let onChange: (Bool) -> Void
    private let places: SearchPlaces
    /// 찾을 곳이 바뀌었다 (찾기가 이름을 다시 모은다)
    private let onPlaces: () -> Void
    /// 사이드바 설정 (없으면 구역을 두지 않는다)
    let side: SideDesk?
    /// 폴더 줄을 누르면 새 탭에서 연다 (끄면 지금 탭. ⌘를 누른 채면 반대로)
    @Published var sideNewTab = true { didSet { if sideNewTab != oldValue { side?.set(.newTab, sideNewTab) } } }
    /// 이미 열린 폴더는 새로 열지 않고 그 탭으로 간다
    @Published var sideReuseTab = true { didSet { if sideReuseTab != oldValue { side?.set(.reuseTab, sideReuseTab) } } }
    /// 즐겨찾기·위치를 고정한 곳보다 위에 둔다
    @Published var sideCommonFirst = false { didSet { if sideCommonFirst != oldValue { side?.set(.commonFirst, sideCommonFirst) } } }
    /// 미리 볼 수 있는 파일을 고르면 미리 보기 카드를 띄운다
    @Published var showCard = true { didSet { if !refreshingSide && showCard != oldValue { side?.set(.card, showCard) } } }
    @Published var showPreview = false { didSet { if !refreshingSide && showPreview != oldValue { side?.setPreviewOpen(showPreview) } } }
    /// 남은 최근 위치 수 (설정 창을 열 때와 비운 뒤에 읽는다)
    @Published private(set) var recentCount = 0
    func clearRecent() {
        side?.clearRecent()
        recentCount = side?.recentCount() ?? 0
    }
    @Published var startRecent = true { didSet { if !refreshingSide && startRecent != oldValue { side?.set(.startRecent, startRecent) } } }
    /// 새 탭 위쪽에 아직 써 보지 않은 기능을 카드로 보인다 (Windows와 같은 설정)
    @Published var showTips = true { didSet { if !refreshingSide && showTips != oldValue { side?.set(.tips, showTips) } } }
    /// 좁은 칸: 켜면 옆으로 밀어 보기(가로 스크롤), 끄면 뒤쪽 열 숨기기 (Windows와 같은 설정)
    @Published var wideCols = true { didSet { if !refreshingSide && wideCols != oldValue { side?.set(.wideCols, wideCols) } } }
    // Link (Windows 설정 › Link와 같은 일): 고치는 길은 Links.swift
    @Published var linkZones = true { didSet { if !refreshingSide && linkZones != oldValue { side?.set(.linkZones, linkZones) } } }
    @Published var links: [FolderLink] = []
    @Published var linkMarks: [String] = []
    @Published var linkHasPrev = false
    /// 마지막으로 한 일의 알림 (안 된 까닭이면 failed)
    @Published var linkNote: (text: String, failed: Bool)?
    /// 다시 읽기 차례 (늦게 끝난 옛 읽기가 새 결과를 덮지 않게)
    var linkRefresh = 0
    /// 그림판의 '폴더' 판에 보이는 폴더들
    @Published var linkTray: [String] = []
    /// 방금 만들어 이름을 고치게 할 링크의 폴더 (그림판이 그 카드를 놓고 나서 비운다)
    var namingLink: String?
    /// 보고 있는 구역
    @Published var page = SettingsPage.general
    @Published var treeFollow = true { didSet { if !refreshingSide && treeFollow != oldValue { side?.set(.treeFollow, treeFollow) } } }
    @Published var newTabPlace = PaneTab.startPath { didSet { if !refreshingSide && newTabPlace != oldValue { side?.setNewTabPlace(newTabPlace) } } }
    @Published private(set) var placeKeys: [String] = []
    private var refreshingSide = false

    /// 확장자별 우클릭 메뉴 줄 (#179, Windows와 같은 menus.txt). 설정 창을 볼 때 다시 읽는다
    @Published private(set) var menuApps: [MenuApps.App] = MenuApps.all()
    /// 줄을 고친 뒤 알릴 말 (뺐다, 저장하지 못했다)
    @Published private(set) var menuNote: String?

    func refreshMenuApps() { menuApps = MenuApps.all() }

    /// k번째 줄을 한 칸 위나 아래로 (Windows 관리 메뉴의 위로·아래로 옮기기)
    func moveMenuApp(_ k: Int, up: Bool) {
        menuNote = MenuApps.move(k, up: up)
        refreshMenuApps()
    }

    /// k번째 줄을 메뉴에서 뺀다
    func removeMenuApp(_ k: Int) {
        let gone = menuApps.indices.contains(k) ? menuApps[k] : nil
        menuNote = MenuApps.remove(k) ?? gone.map { "‘.\($0.ext)’ 파일의 첫 메뉴에서 ‘\($0.label)’를 뺐어요" }
        refreshMenuApps()
    }

    /// 늘 보일 곳은 세션에 적힌 순서 그대로 둔다. 알려진 폴더 이름만 대소문자를 가리지 않는다
    static let userPlaces: [(key: String, name: String)] = [
        ("desktop", "데스크탑"), ("downloads", "다운로드"), ("documents", "문서"),
        ("pictures", "그림"), ("music", "음악"), ("videos", "동영상"),
    ]

    static func placeID(_ key: String) -> String {
        userPlaces.first { $0.key == key.lowercased() }?.key ?? key
    }

    func hasPlace(_ key: String) -> Bool {
        let id = Self.placeID(key)
        return placeKeys.contains { Self.placeID($0) == id }
    }

    /// 세션의 places=는 쉼표로 나눈 한 줄이다. 다시 읽을 때 다른 경로가 될 값은 더할 수 없다
    static func canAddPlace(_ key: String) -> Bool {
        !key.isEmpty && !key.contains(",") && !key.contains(where: \.isNewline)
            && key == key.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func setPlace(_ key: String, _ on: Bool) {
        guard let side, hasPlace(key) != on else { return }
        let id = Self.placeID(key)
        if on && !Self.canAddPlace(id) { return }
        let next = on ? placeKeys + [id] : placeKeys.filter { Self.placeID($0) != id }
        side.setPlaces(next)
        placeKeys = side.places()
    }

    /// 테마: 0 맥 설정을 따름, 1 밝게, 2 어둡게
    @Published var theme = 0 { didSet { if theme != oldValue { side?.setLook(.theme, theme) } } }
    /// 글꼴 무리 이름: 빈 글자는 기본 (맥 시스템 글꼴. Windows의 기본은 맑은 고딕)
    @Published var font = "" { didSet { if font != oldValue { side?.setFont(font) } } }
    /// 고를 수 있는 글꼴: 이 맥에 깔린 글꼴 무리 (이름순)
    static var fontFamilies: [String] { NSFontManager.shared.availableFontFamilies.filter { !$0.hasPrefix(".") }.sorted() }
    /// 날짜 꼴: 0 "오늘 오후 2:32", 1 "2026-11-03 09:12"
    @Published var dates = 0 { didSet { if dates != oldValue { side?.setLook(.dates, dates) } } }
    /// Workspace 보기: 0 아이콘 나열(레일), 1 목록, 2 회전판 (SpaceView)
    @Published var spaceView = 0 { didSet { if spaceView != oldValue { side?.setLook(.spaces, spaceView) } } }
    /// 레일을 둘 변: 0 왼쪽, 1 오른쪽, 2 위, 3 아래 (RailEdge)
    @Published var rail = 0 { didSet { if rail != oldValue { side?.setLook(.rail, rail) } } }

    /// 기본 보기 (#177, Windows와 같은 설정·같은 파일): 정렬 기준·차례·분류·보기 형태. 바꾸면 바로 저장한다 (칸은 그대로).
    /// 기준을 바꾸면 차례는 그 기준의 처음 차례로 (열 머리를 누를 때와 같다)
    @Published var defKey: SortKey = .name { didSet { if !refreshingSide && defKey != oldValue { defDesc = defKey.startsDesc; pushDefaultView() } } }
    @Published var defDesc = false { didSet { if !refreshingSide && defDesc != oldValue { pushDefaultView() } } }
    @Published var defGroup: GroupKey = .none { didSet { if !refreshingSide && defGroup != oldValue { pushDefaultView() } } }
    /// 보기 형태 메뉴의 번호 (PaneLook.viewChoices)
    @Published var defView = ViewStop.list.rawValue { didSet { if !refreshingSide && defView != oldValue { pushDefaultView() } } }

    private func pushDefaultView() {
        let v = PaneLook.view(choice: defView)
        side?.setDefaultView(PaneLook(sort: SortOrder(key: defKey, desc: defDesc, group: defGroup), stop: v.stop, tree: v.tree))
    }

    /// 모든 칸에 적용… (메인 창이 먼저 묻는다)
    func applyDefaultView() { side?.applyDefaultView() }

    /// 보기 메뉴나 Workspace 전환으로 바뀐 값을 읽는다. 읽은 값을 다시 저장하지 않는다
    func refreshSide() {
        guard let side else { return }
        refreshingSide = true
        defer { refreshingSide = false }
        showCard = side.get(.card)
        showPreview = side.previewOpen()
        startRecent = side.get(.startRecent)
        showTips = side.get(.tips)
        recentCount = side.recentCount()
        treeFollow = side.get(.treeFollow)
        wideCols = side.get(.wideCols)
        linkZones = side.get(.linkZones)
        newTabPlace = side.newTabPlace()
        placeKeys = side.places()
        let def = side.defaultView()
        (defKey, defDesc, defGroup, defView) = (def.sort.key, def.sort.desc, def.sort.group, def.viewChoice)
    }

    /// 작업 공간들 (순서대로)과 지금 공간
    @Published private(set) var spaces: [WorkspaceInfo] = []
    @Published private(set) var currentSpace = 0
    private let desk: WorkspaceDesk

    /// 작업 공간 목록을 다시 읽는다 (창 쪽에서 만들거나 지우거나 이름을 바꿨을 때도 부른다)
    func refreshSpaces() {
        spaces = desk.list()
        currentSpace = desk.current()
    }

    func setColor(_ i: Int, _ color: String) {
        if desk.setColor(i, color) { refreshSpaces() }
    }

    /// 아이콘을 넣지 못한 까닭 (설정 창에 보인다. 다음에 잘 되면 사라진다)
    @Published private(set) var iconError: String?

    /// 그림 고르기…: 고르게 하고 그 공간의 아이콘으로 넣는다
    func pickIcon(_ i: Int) {
        if let path = desk.pickIcon() { setIcon(i, from: path) }
    }

    func setIcon(_ i: Int, from path: String) {
        iconError = desk.setIcon(i, path)
        refreshSpaces()
    }

    /// 기본 아이콘 가운데 하나를 고른다 (넣지 못한 그림의 알림은 지운다)
    func setBuiltin(_ i: Int, _ id: String) {
        if desk.setBuiltin(i, id) {
            iconError = nil
            refreshSpaces()
        }
    }

    func resetIcon(_ i: Int) {
        if desk.resetIcon(i) {
            iconError = nil
            refreshSpaces()
        }
    }

    /// 공간 from을 자리 to로 옮긴다 (to는 옮긴 뒤의 자리)
    func moveSpace(_ from: Int, to: Int) {
        guard spaces.indices.contains(from), spaces.indices.contains(to), from != to else { return }
        if desk.move(from, to) { refreshSpaces() }
    }

    /// 목록에서 끌어 놓았다 (SwiftUI의 onMove: 놓을 자리는 옮기기 전의 줄 사이 번호)
    func dropSpaces(_ from: IndexSet, before gap: Int) {
        guard let i = from.first else { return }
        moveSpace(i, to: gap > i ? gap - 1 : gap)
    }

    init(indexAtStartup: Bool, save: @escaping (Bool) -> Bool, onChange: @escaping (Bool) -> Void, places: SearchPlaces, onPlaces: @escaping () -> Void,
         spaces desk: WorkspaceDesk = .none, side: SideDesk? = nil) {
        self.desk = desk
        self.side = side
        if let side {
            sideNewTab = side.get(.newTab)
            sideReuseTab = side.get(.reuseTab)
            sideCommonFirst = side.get(.commonFirst)
            theme = side.look(.theme)
            let stored = side.font()
            font = TypeStyle.installed(stored) ? stored : ""  // 이 맥에 없는 글꼴은 기본으로 보인다 (화면도 기본으로 그린다)
            dates = side.look(.dates)
            spaceView = side.look(.spaces)
            rail = side.look(.rail) == RailEdge.right.rawValue ? RailEdge.right.rawValue : RailEdge.left.rawValue  // 위·아래는 맥에서 왼쪽
        }
        self.indexAtStartup = indexAtStartup
        self.save = save
        self.onChange = onChange
        self.places = places
        self.onPlaces = onPlaces
        icloud = places.icloud()
        folders = places.folders()
        refreshSide()
        refreshSpaces()
    }

    /// 폴더 더하기…: 고르게 하고 넣는다
    func pickFolders() { addFolders(places.pick()) }

    /// 더 찾을 폴더에 넣는다 (이미 있는 것은 그대로). 하나라도 넣었으면 찾기에 알린다
    func addFolders(_ paths: [String]) {
        var added = false
        for p in paths where !folders.contains(p) {
            if places.add(p) { added = true } else { failed = true }
        }
        folders = places.folders()
        if added {
            failed = false
            onPlaces()
        }
    }

    func removeFolder(_ path: String) {
        guard folders.contains(path) else { return }
        if places.remove(path) {
            failed = false
            folders = places.folders()
            onPlaces()
        } else {
            failed = true
        }
    }
}

/// 설정 화면이 잰 내용 높이를 위로 올리는 길
private struct SettingsHeightKey: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

/// 설정 창의 구역
enum SettingsPage: String {
    case general = "일반", sidebar = "사이드바", workspace = "작업 공간", links = "링크", search = "찾기"
}

/// 설정 화면 (SwiftUI: 단순한 화면이라 맥의 설정 꼴을 그대로 쓴다)
struct SettingsView: View {
    @ObservedObject var model: SettingsModel
    @State private var disks: [String] = []

    private var pages: [SettingsPage] {
        var result: [SettingsPage] = model.side == nil ? [] : [.general, .sidebar]
        if model.side != nil || !model.spaces.isEmpty { result.append(.workspace) }
        if model.side != nil { result.append(.links) }
        return result + [.search]
    }

    private var page: SettingsPage { pages.contains(model.page) ? model.page : (pages.first ?? .search) }

    /// 창이 쓸 수 있는 가장 큰 높이: 화면의 쓸 수 있는 높이에서 제목 줄과 여백을 뺀다 (작은 화면에서 아래쪽이 화면 밖으로 나가지 않게)
    static var heightCap: CGFloat { max(320, (NSScreen.main?.visibleFrame.height ?? 800) - 60) }

    /// 내용이 화면에 다 들어가면 내용 높이만큼, 넘치면 화면 높이까지만 쓰고 안에서 스크롤한다
    var body: some View {
        VStack(spacing: 0) {
            if pages.count > 1 {
                Picker("설정 구역", selection: Binding(get: { page }, set: { model.page = $0 })) {
                    ForEach(pages, id: \.self) { p in Text(p.rawValue).tag(p) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .padding(.horizontal, 20)
                .padding(.top, 12)
            }
            ScrollView(.vertical) {
                Group { if page == .links { linkPage } else { form } }
                    .fixedSize(horizontal: false, vertical: true)
                    .background(GeometryReader { g in Color.clear.preference(key: SettingsHeightKey.self, value: g.size.height) })
            }
            .id(page)  // 구역을 바꾸면 맨 위부터 보인다
            .onPreferenceChange(SettingsHeightKey.self) { h in if h > 0 { contentHeight = h } }
            .frame(height: min(contentHeight, Self.heightCap - (pages.count > 1 ? 48 : 0)))
            .overlay(alignment: .bottom) { if page == .links { LinkNote(model: model) } }
        }
        .frame(width: 460)
    }

    /// 내용의 높이 (잰 값. 재기 전에는 넉넉히 둔다)
    @State private var contentHeight: CGFloat = 600

    private var form: some View {
        Form {
            switch page {
            case .general:
                startSection
                cardSection
                lookSection
                if model.side != nil { listSection }
                if model.side != nil { menuSection }
                UpdateSection(updater: .shared)
            case .sidebar:
                sideSection
                placesSection
            case .workspace:
                if model.side != nil { workspaceLookSection }
                if !model.spaces.isEmpty { spacesSection }
            case .links:
                EmptyView()  // 그림판 (linkPage)
            case .search:
                searchSections
            }
        }
        .formStyle(.grouped)
    }

    private var searchSections: some View {
        Group {
            Section {
                Toggle("앱을 켤 때 파일 이름 모아 두기", isOn: $model.indexAtStartup)
            } header: {
                Text("찾기")
            } footer: {
                VStack(alignment: .leading, spacing: 4) {
                    Text("켜 두면 ⌘F를 누르자마자 찾을 수 있어요. 이름만 메모리에 두고 디스크에는 저장하지 않아요.")
                    Text("꺼 두면 ⌘F를 처음 누를 때 모으기 시작해요.")
                    if model.failed {
                        Text("설정을 저장하지 못했어요.").foregroundStyle(.red)
                    }
                }
                .font(.callout)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Section {
                LabeledContent("홈 폴더") { Text("늘 찾아요") }
                LabeledContent("응용 프로그램") { Text("늘 찾아요") }
                Toggle("iCloud Drive", isOn: $model.icloud)
                ForEach(model.folders, id: \.self) { folder in
                    HStack(spacing: 8) {
                        Image(nsImage: NSWorkspace.shared.icon(forFile: folder))
                            .resizable()
                            .frame(width: 20, height: 20)
                            .accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(Fmt.displayName(folder))
                            Text(Fmt.displayPath(folder))
                                .font(.callout)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .truncationMode(.head)
                        }
                        Spacer()
                        Button {
                            model.removeFolder(folder)
                        } label: {
                            Image(systemName: "minus.circle")
                        }
                        .buttonStyle(.borderless)
                        .help("찾을 곳에서 빼기")
                        .accessibilityLabel("\(Fmt.displayName(folder)) 빼기")
                    }
                }
                Button("폴더 더하기…") { model.pickFolders() }
            } header: {
                Text("찾을 곳")
            } footer: {
                Text("외장 디스크나 NAS의 폴더를 더할 수 있어요. 꽂혀 있거나 연결돼 있을 때만 찾아요.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }
}

extension SettingsView {
    var startSection: some View {
        Section {
            Picker("새 탭에서 열 곳", selection: $model.newTabPlace) {
                Text("시작 화면").tag(PaneTab.startPath)
                Text("지금 폴더").tag("::same")
                Text("홈 폴더").tag(NSHomeDirectory())
                // 다른 폴더나 다른 운영 체제에서 적은 값도 바꾸기 전까지는 그대로 둔다
                if ![PaneTab.startPath, "::same", NSHomeDirectory()].contains(model.newTabPlace) {
                    Text(verbatim: model.newTabPlace).tag(model.newTabPlace)
                }
            }
            Toggle(isOn: $model.showTips) {
                Text("써 볼 기능 보이기")
                Text("새 탭 위쪽에 아직 써 보지 않은 기능을 카드로 보여요")
            }
            Toggle("최근 위치 기록하고 보이기", isOn: $model.startRecent)
            LabeledContent {
                Button("비우기") { model.clearRecent() }
                    .disabled(model.recentCount == 0)
            } label: {
                Text("최근 위치 비우기")
                Text(model.recentCount == 0 ? "남은 최근 위치가 없어요" : "남은 최근 위치 \(model.recentCount)곳을 지워요")
            }
        } header: {
            Text("새 탭")
        } footer: {
            Text("최근 위치를 끄면 방문 기록을 더 남기지 않고 시작 화면과 명령 메뉴(⌘K)에서 최근 위치를 숨겨요.")
        }
    }

    /// 우클릭 메뉴 (#179, Windows 설정 › 일반의 '우클릭 메뉴' 카드와 같다): 확장자별로 둔 앱마다 한 줄, 관리 메뉴로 옮기고 뺀다
    var menuSection: some View {
        Section {
            if model.menuApps.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    Text("확장자별로 둔 앱이 없어요")
                    Text("파일 우클릭 › 다른 앱으로 열기 › 첫 메뉴에 두기에서 앱을 고르면 열기 아래에 보여요")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            } else {
                ForEach(Array(model.menuApps.enumerated()), id: \.offset) { k, app in
                    HStack(spacing: 8) {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(verbatim: ".\(app.ext) · \(app.label)")
                            Text(verbatim: "\(app.id) · 이 종류의 파일을 우클릭하면 열기 바로 아래에 보여요")
                                .font(.callout)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                        Spacer()
                        Menu("관리") {
                            if k > 0 { Button("위로 옮기기") { model.moveMenuApp(k, up: true) } }
                            if k + 1 < model.menuApps.count { Button("아래로 옮기기") { model.moveMenuApp(k, up: false) } }
                            if model.menuApps.count > 1 { Divider() }
                            Button("메뉴에서 빼기") { model.removeMenuApp(k) }
                        }
                        .fixedSize()
                        .accessibilityLabel("\(app.label) 관리")
                    }
                }
            }
        } header: {
            Text("우클릭 메뉴")
        } footer: {
            if let note = model.menuNote {
                Text(note)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .onAppear { model.refreshMenuApps() }
    }

    /// 미리 보기 창은 작업 공간별로, 카드는 모든 공간에 적용한다
    var cardSection: some View {
        Section {
            Toggle("지금 작업 공간에 미리 보기 창 열기", isOn: $model.showPreview)
            Toggle("미리 보기 카드 보이기", isOn: $model.showCard)
        } header: {
            Text("미리 보기")
        } footer: {
            Text("오른쪽 미리 보기 창(⌥P)이 열려 있으면 카드는 뜨지 않아요. 둘 다 꺼도 Space로 훑어볼 수 있어요.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// 화면: 테마, 글꼴, 날짜 꼴 (Windows와 같은 설정, 같은 파일)
    var lookSection: some View {
        Section {
            Picker("테마", selection: $model.theme) {
                Text("맥 설정 따르기").tag(0)
                Text("밝게").tag(1)
                Text("어둡게").tag(2)
            }
            Picker("글꼴", selection: $model.font) {
                Text("기본 (시스템 글꼴)").tag("")
                Divider()
                ForEach(SettingsModel.fontFamilies, id: \.self) { Text($0).tag($0) }
            }
            Picker("날짜", selection: $model.dates) {
                Text("오늘 오후 2:32").tag(0)
                Text("2026-11-03 09:12").tag(1)
            }
            Picker(selection: $model.wideCols) {
                Text("가로 스크롤").tag(true)
                Text("열 숨기기").tag(false)
            } label: {
                Text("좁은 칸")
                Text("목록 보기에서 칸이 좁을 때 옆으로 밀어 보거나, 뒤쪽 열을 숨겨요")
            }
            .pickerStyle(.segmented)
        } header: {
            Text("화면")
        }
    }

    /// 목록: 기본 보기 (Windows와 같은 설정, 같은 파일). 칸에서 바꾼 정렬·보기는 칸마다 따로 남는다
    var listSection: some View {
        Section {
            Picker("기본 정렬", selection: $model.defKey) {
                ForEach(SortKey.menu, id: \.1) { Text($0.0).tag($0.1) }
            }
            Picker("차례", selection: $model.defDesc) {
                Text("오름차순").tag(false)
                Text("내림차순").tag(true)
            }
            Picker("기본 분류", selection: $model.defGroup) {
                ForEach(GroupKey.menu, id: \.1) { Text($0.0).tag($0.1) }
            }
            Picker("기본 보기 형태", selection: $model.defView) {
                ForEach(PaneLook.viewChoices, id: \.1) { Text($0.0).tag($0.1) }
            }
            LabeledContent("모든 칸에 적용") {
                Button("적용…") { model.applyDefaultView() }
            }
        } header: {
            Text("목록")
        }
    }

    var workspaceLookSection: some View {
        Section {
            // Windows와 같은 차례: 아이콘 나열, 회전판, 목록
            Picker(selection: $model.spaceView) {
                Text("아이콘 나열").tag(SpaceView.rail.rawValue)
                Text("회전판").tag(SpaceView.carousel.rawValue)
                Text("목록").tag(SpaceView.list.rawValue)
            } label: {
                Text("작업 공간 표시")
                Text("아이콘을 창 가장자리에 늘어놓거나, 사이드바 맨 위에서 돌려 보거나 목록에서 골라요")
            }
            .pickerStyle(.segmented)
            if model.spaceView == SpaceView.rail.rawValue {
                Picker(selection: $model.rail) {
                    Text("왼쪽").tag(RailEdge.left.rawValue)
                    Text("오른쪽").tag(RailEdge.right.rawValue)
                } label: {
                    Text("작업 공간 아이콘")
                    Text("작업 공간 아이콘 모음을 창의 어느 쪽에 둘지 골라요")
                }
            }
        } header: {
            Text("표시 방식")
        }
    }

    /// 사이드바: 폴더 줄을 눌렀을 때 어디에 열지 (Windows와 같은 설정, 같은 파일)
    var sideSection: some View {
        Section {
            Toggle("폴더를 새 탭에서 열기", isOn: $model.sideNewTab)
            Toggle("열려 있는 폴더는 그 탭으로", isOn: $model.sideReuseTab)
            Toggle("지금 폴더까지 트리 펼치기", isOn: $model.treeFollow)
            Picker("위에 둘 구역", selection: $model.sideCommonFirst) {
                Text("고정한 곳 먼저").tag(false)
                Text("즐겨찾기 먼저").tag(true)
            }
        } header: {
            Text("사이드바")
        } footer: {
            Text("⌘를 누른 채 폴더를 누르면 새 탭에서 열기 설정과 반대로 열어요.")
        }
    }

    /// 연결이 끊긴 디스크도 목록에 남겨, 사용자가 그 줄을 직접 끌 때만 뺀다
    private var diskKeys: [String] {
        var keys = disks
        for key in model.placeKeys where !SettingsModel.userPlaces.contains(where: { $0.key == key.lowercased() }) && !keys.contains(key) {
            keys.append(key)
        }
        return keys
    }

    private func readDisks() {
        disks = FileManager.default.mountedVolumeURLs(includingResourceValuesForKeys: nil, options: .skipHiddenVolumes)?.map(\.path) ?? []
    }

    private func placeToggle(_ key: String, _ title: String) -> some View {
        let available = SettingsModel.canAddPlace(key) || model.hasPlace(key)
        return Toggle(isOn: Binding(get: { model.hasPlace(key) }, set: { model.setPlace(key, $0) })) {
            Text(verbatim: title).lineLimit(1).truncationMode(.middle)
            if !available { Text("이 경로는 설정 파일에 저장할 수 없어요.") }
        }
        .disabled(!available)
    }

    var placesSection: some View {
        Section {
            ForEach(SettingsModel.userPlaces, id: \.key) { place in
                placeToggle(place.key, place.name)
            }
            ForEach(diskKeys, id: \.self) { path in
                placeToggle(path, path == "/" ? "시동 디스크 (/)" : path)
            }
        } header: {
            Text("늘 보일 곳")
        } footer: {
            Text("고른 순서대로 ‘이 Mac’ 아래에 보여요. 디스크는 연결돼 있을 때만 보여요.")
        }
        .onAppear { readDisks() }
        .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didMountNotification)) { _ in readDisks() }
        .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didUnmountNotification)) { _ in readDisks() }
    }

    /// 작업 공간: 줄을 끌어 순서를 바꾸고, 색 점을 눌러 색을 고른다
    var spacesSection: some View {
        Section {
            ForEach(Array(model.spaces.enumerated()), id: \.element.name) { i, space in
                HStack(spacing: 8) {
                    Menu {
                        ForEach(WorkspaceDesk.colors, id: \.key) { choice in
                            Button {
                                model.setColor(i, choice.key)
                            } label: {
                                Label {
                                    Text(choice.name)
                                } icon: {
                                    Image(nsImage: WorkspaceSwitch.tile(color: Pal.workspace(choice.key), side: 14))
                                }
                            }
                        }
                        Divider()
                        Menu("아이콘") {
                            ForEach(WorkspaceStore.builtinIcons, id: \.id) { icon in
                                if icon.groupStart { Divider() }
                                Toggle(isOn: Binding(get: { space.builtin == icon.id }, set: { _ in model.setBuiltin(i, icon.id) })) {
                                    Label {
                                        Text(icon.name)
                                    } icon: {
                                        Image(nsImage: WorkspaceSwitch.tile(color: Pal.workspace(space.color), side: 14, builtin: icon.id))
                                    }
                                }
                            }
                        }
                        Button("그림 고르기…") { model.pickIcon(i) }
                        Button("기본 그림으로") { model.resetIcon(i) }.disabled(space.icon == nil && space.builtin == nil)
                    } label: {
                        Image(nsImage: WorkspaceSwitch.tile(color: Pal.workspace(space.color), side: 16, icon: space.icon, builtin: space.builtin))
                    }
                    .menuStyle(.borderlessButton)
                    .menuIndicator(.hidden)
                    .fixedSize()
                    .help("색과 그림 고르기")
                    .accessibilityLabel("\(space.name) 색과 그림")
                    Text(space.name)
                    Spacer()
                    if i == model.currentSpace {
                        Image(systemName: "checkmark")
                            .foregroundStyle(.secondary)
                            .accessibilityLabel("지금 작업 공간")
                    }
                }
                .contextMenu {
                    Button("위로 옮기기") { model.moveSpace(i, to: i - 1) }.disabled(i == 0)
                    Button("아래로 옮기기") { model.moveSpace(i, to: i + 1) }.disabled(i == model.spaces.count - 1)
                }
                .accessibilityAction(named: "위로 옮기기") { model.moveSpace(i, to: i - 1) }
                .accessibilityAction(named: "아래로 옮기기") { model.moveSpace(i, to: i + 1) }
            }
            .onMove { model.dropSpaces($0, before: $1) }
        } header: {
            Text("작업 공간")
        } footer: {
            VStack(alignment: .leading, spacing: 4) {
                Text("줄을 끌어 순서를 바꿔요. ⌃1부터 ⌃9까지가 이 순서를 따라요.")
                Text("그림은 PNG 파일을 쓸 수 있어요. 고른 그림은 사카두가 따로 넣어 둬서, 원본을 옮기거나 지워도 남아요.")
                if let why = model.iconError {
                    Text(why).foregroundStyle(.red)
                }
            }
            .font(.callout)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// 설정 창 (⌘,). 하나만 띄운다
@MainActor final class SettingsWindow {
    private var window: NSWindow?
    private(set) var model: SettingsModel?

    func show(model make: () -> SettingsModel) {
        if window == nil {
            let m = make()
            model = m
            let host = NSHostingController(rootView: SettingsView(model: m))
            let w = NSWindow(contentViewController: host)
            w.title = "설정"
            w.styleMask = [.titled, .closable]
            w.isReleasedWhenClosed = false
            w.center()
            window = w
        }
        window?.makeKeyAndOrderFront(nil)
    }

    var isVisible: Bool { window?.isVisible == true }
    /// 확인용: 그림 찍기가 이 창을 찍는다
    var debugWindow: NSWindow? { window }
    func close() { window?.close() }
    /// 확인용: 시험이 넣은 가짜 값을 버린다 (다음에 열면 진짜 값으로 새로 만든다)
    func forget() { window = nil; model = nil }
}
