import AppKit
import SwiftUI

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
    @Published private(set) var failed = false
    private var reverting = false
    private let save: (Bool) -> Bool
    private let onChange: (Bool) -> Void

    init(indexAtStartup: Bool, save: @escaping (Bool) -> Bool, onChange: @escaping (Bool) -> Void) {
        self.indexAtStartup = indexAtStartup
        self.save = save
        self.onChange = onChange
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
