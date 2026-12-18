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
    @Published var showCard = true { didSet { if showCard != oldValue { side?.set(.card, showCard) } } }

    /// 테마: 0 맥 설정을 따름, 1 밝게, 2 어둡게
    @Published var theme = 0 { didSet { if theme != oldValue { side?.setLook(.theme, theme) } } }
    /// 날짜 꼴: 0 "오늘 오후 2:32", 1 "2026-11-03 09:12"
    @Published var dates = 0 { didSet { if dates != oldValue { side?.setLook(.dates, dates) } } }
    /// Workspace 보기: 0 아이콘 나열(레일), 1 목록, 2 회전판 (SpaceView)
    @Published var spaceView = 0 { didSet { if spaceView != oldValue { side?.setLook(.spaces, spaceView) } } }
    /// 레일을 둘 변: 0 왼쪽, 1 오른쪽, 2 위, 3 아래 (RailEdge)
    @Published var rail = 0 { didSet { if rail != oldValue { side?.setLook(.rail, rail) } } }

    /// 창 쪽에서 바뀐 값을 다시 읽는다 (보기 메뉴에서 카드를 켜고 껐을 때)
    func refreshSide() {
        guard let side else { return }
        showCard = side.get(.card)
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
            showCard = side.get(.card)
            theme = side.look(.theme)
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

/// 설정 화면 (SwiftUI: 단순한 화면이라 맥의 설정 꼴을 그대로 쓴다)
struct SettingsView: View {
    @ObservedObject var model: SettingsModel

    /// 창이 쓸 수 있는 가장 큰 높이: 화면의 쓸 수 있는 높이에서 제목 줄과 여백을 뺀다 (작은 화면에서 아래쪽이 화면 밖으로 나가지 않게)
    static var heightCap: CGFloat { max(320, (NSScreen.main?.visibleFrame.height ?? 800) - 60) }

    /// 내용이 화면에 다 들어가면 내용 높이만큼, 넘치면 화면 높이까지만 쓰고 안에서 스크롤한다
    var body: some View {
        ScrollView(.vertical) {
            form.fixedSize(horizontal: false, vertical: true)
                .background(GeometryReader { g in Color.clear.preference(key: SettingsHeightKey.self, value: g.size.height) })
        }
        .onPreferenceChange(SettingsHeightKey.self) { h in if h > 0 { contentHeight = h } }
        .frame(width: 460, height: min(contentHeight, Self.heightCap))
    }

    /// 내용의 높이 (잰 값. 재기 전에는 넉넉히 둔다)
    @State private var contentHeight: CGFloat = 600

    private var form: some View {
        Form {
            if !model.spaces.isEmpty { spacesSection }
            if model.side != nil { lookSection }
            if model.side != nil { sideSection }
            if model.side != nil { cardSection }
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
        .formStyle(.grouped)
    }
}

extension SettingsView {
    /// 미리 보기 카드: 켜고 끄기 (세션 파일의 autopreview)
    var cardSection: some View {
        Section {
            Toggle("미리 보기 카드 보이기", isOn: $model.showCard)
        } header: {
            Text("미리 보기")
        } footer: {
            Text("그림·PDF·글 파일 하나를 고르면 옆 칸에 작은 미리 보기가 떠요. 꺼도 Space로 훑어볼 수 있어요.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// 화면: 테마와 날짜 꼴 (Windows와 같은 설정, 같은 파일)
    var lookSection: some View {
        Section {
            Picker("테마", selection: $model.theme) {
                Text("맥 설정 따르기").tag(0)
                Text("밝게").tag(1)
                Text("어둡게").tag(2)
            }
            Picker("날짜", selection: $model.dates) {
                Text("오늘 오후 2:32").tag(0)
                Text("2026-11-03 09:12").tag(1)
            }
            // Windows와 같은 차례: 아이콘 나열, 회전판, 목록
            Picker(selection: $model.spaceView) {
                Text("아이콘 나열").tag(SpaceView.rail.rawValue)
                Text("회전판").tag(SpaceView.carousel.rawValue)
                Text("목록").tag(SpaceView.list.rawValue)
            } label: {
                Text("Workspace 표시")
                Text("아이콘을 창 가장자리에 늘어놓거나, 사이드바 맨 위에서 돌려 보거나 목록에서 골라요")
            }
            .pickerStyle(.segmented)
            if model.spaceView == SpaceView.rail.rawValue {
                Picker(selection: $model.rail) {
                    Text("왼쪽").tag(RailEdge.left.rawValue)
                    Text("오른쪽").tag(RailEdge.right.rawValue)
                } label: {
                    Text("Workspace 아이콘")
                    Text("Workspace 아이콘 모음을 창의 어느 쪽에 둘지 골라요")
                }
            }
        } header: {
            Text("화면")
        }
    }

    /// 사이드바: 폴더 줄을 눌렀을 때 어디에 열지 (Windows와 같은 설정, 같은 파일)
    var sideSection: some View {
        Section {
            Toggle("폴더를 새 탭에서 열기", isOn: $model.sideNewTab)
            Toggle("열려 있는 폴더는 그 탭으로", isOn: $model.sideReuseTab)
            Picker("위에 둘 구역", selection: $model.sideCommonFirst) {
                Text("Pinned 먼저").tag(false)
                Text("Global 먼저").tag(true)
            }
        } header: {
            Text("사이드바")
        } footer: {
            VStack(alignment: .leading, spacing: 4) {
                Text("사이드바의 폴더를 누르면 새 탭으로 열어요. ⌘를 누른 채 누르면 반대로 열어요.")
                Text("이미 탭에 열린 폴더면 새로 열지 않고 그 탭으로 가요.")
            }
            .font(.callout)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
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
                            .accessibilityLabel("지금 Workspace")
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
            Text("Workspace")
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
