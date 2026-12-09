import AppKit
import SwiftUI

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

    init(indexAtStartup: Bool, save: @escaping (Bool) -> Bool, onChange: @escaping (Bool) -> Void, places: SearchPlaces, onPlaces: @escaping () -> Void) {
        self.indexAtStartup = indexAtStartup
        self.save = save
        self.onChange = onChange
        self.places = places
        self.onPlaces = onPlaces
        icloud = places.icloud()
        folders = places.folders()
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

/// 설정 화면 (SwiftUI: 단순한 화면이라 맥의 설정 꼴을 그대로 쓴다)
struct SettingsView: View {
    @ObservedObject var model: SettingsModel

    var body: some View {
        Form {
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
        .frame(width: 460)
        .fixedSize(horizontal: false, vertical: true)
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
    func close() { window?.close() }
    /// 확인용: 시험이 넣은 가짜 값을 버린다 (다음에 열면 진짜 값으로 새로 만든다)
    func forget() { window = nil; model = nil }
}
