//
//  SettingsView.swift
//  The settings window, laid out like System Settings (docs/redesign/index.html): a sidebar of
//  panes, each a grouped form. Only what the engine does today is here.
//

import AppKit
import Combine
import SwiftUI

enum Pane: String, CaseIterable, Identifiable {
    case general, typing, autocorrect, apps, compat, about
    var id: String { rawValue }

    var title: String {
        switch self {
        case .general: "Chung"
        case .typing: "Kiểu gõ"
        case .autocorrect: "Tự sửa lỗi"
        case .apps: "Ứng dụng và trang web"
        case .compat: "Tương thích"
        case .about: "Giới thiệu"
        }
    }

    /// Plain SF Symbols, drawn by the sidebar itself (tinted, like Continuo's settings).
    var symbol: String {
        switch self {
        case .general: "gearshape"
        case .typing: "keyboard"
        case .autocorrect: "wand.and.stars"
        case .apps: "square.grid.2x2"
        case .compat: "wrench.and.screwdriver"
        case .about: "info.circle"
        }
    }

    /// Sidebar groups; header-less sections draw the gaps between them.
    static let sections: [[Pane]] = [[.general, .typing, .autocorrect], [.apps, .compat], [.about]]
}

/// A native NavigationSplitView: macOS draws the sidebar glass (an inset floating card on 26)
/// with the traffic lights on it. Same build as Continuo's SettingsRootView.
struct SettingsView: View {
    @ObservedObject var model: SettingsModel
    @Binding var pane: Pane

    var body: some View {
        NavigationSplitView(columnVisibility: .constant(.all)) {
            List(selection: Binding(get: { pane }, set: { if let p = $0 { pane = p } })) {
                ForEach(Pane.sections, id: \.self) { group in
                    Section {
                        ForEach(group) { p in
                            Label(p.title, systemImage: p.symbol)
                                .tag(p)
                        }
                    }
                }
            }
            .toolbar(removing: .sidebarToggle)
        } detail: {
            detail
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                .ignoresSafeArea(.container, edges: .top)
        }
        .navigationSplitViewStyle(.balanced)
        // no min/ideal frame here: the window owns its size (SettingsWindow)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        // NavigationSplitView ignores column widths on macOS 26: pin the sidebar directly
        .background(SidebarWidthLock(width: 220))
    }

    private var detail: some View {
        Group {
            switch pane {
            case .general: GeneralPane(model: model)
            case .typing: TypingPane(model: model)
            case .autocorrect: AutocorrectPane(model: model)
            case .apps: AppsPane(model: model)
            case .compat: CompatPane(model: model)
            case .about: AboutPane(model: model)
            }
        }
        .formStyle(.grouped)
        .modifier(PaneTitleBar(title: pane.title))
        .background(Color(nsColor: .windowBackgroundColor))
    }
}

/// The pane's name, fixed above the form. On macOS 26 the form scrolls under it behind the
/// system's soft scroll edge (Liquid Glass), as in System Settings; before that, under a bar.
private struct PaneTitleBar: ViewModifier {
    let title: String

    private var label: some View {
        Text(title)
            .font(.system(size: 15, weight: .medium))
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20)
            .padding(.top, 16)
            .padding(.bottom, 10)
    }

    func body(content: Content) -> some View {
        if #available(macOS 26, *) {
            content
                .safeAreaBar(edge: .top, spacing: 0) { label }
                .scrollEdgeEffectStyle(.soft, for: .top)
        } else {
            content.safeAreaInset(edge: .top, spacing: 0) { label.background(.bar) }
        }
    }
}

/// Pins the sidebar column of the split view to a fixed width.
private struct SidebarWidthLock: NSViewRepresentable {
    let width: CGFloat

    func makeNSView(context: Context) -> NSView {
        let v = NSView()
        schedule(v)
        return v
    }

    func updateNSView(_ nsView: NSView, context: Context) { schedule(nsView) }

    private func schedule(_ view: NSView) {
        // the split view appears over the first few layout passes
        for tick in 0...6 {
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(30 * tick)) { [weak view] in
                guard let view else { return }
                MainActor.assumeIsolated { apply(view) }
            }
        }
    }

    @MainActor
    private func apply(_ view: NSView) {
        guard let split = Self.splitView(in: view.window?.contentView),
              let sidebar = split.arrangedSubviews.first else { return }
        for c in sidebar.constraints where c.identifier == "otSidebarWidth" { c.isActive = false }
        let c = sidebar.widthAnchor.constraint(equalToConstant: width)
        c.identifier = "otSidebarWidth"
        c.isActive = true
    }

    @MainActor
    private static func splitView(in view: NSView?) -> NSSplitView? {
        guard let view else { return nil }
        if let s = view as? NSSplitView { return s }
        for sub in view.subviews {
            if let s = splitView(in: sub) { return s }
        }
        return nil
    }
}

/// A row title with a grey line under it, like System Settings.
private struct Described: View {
    let title: String
    let detail: String
    init(_ title: String, _ detail: String) {
        self.title = title
        self.detail = detail
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
            Text(detail).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

// MARK: - Chung

private struct GeneralPane: View {
    @ObservedObject var model: SettingsModel
    @State private var confirmReset = false
    private let timer = Timer.publish(every: 2, on: .main, in: .common).autoconnect()

    var body: some View {
        Form {
            Section {
                VStack(spacing: 6) {
                    Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 64, height: 64)
                    Text("OpenTelex").font(.title2.weight(.semibold))
                    Text("Bộ gõ tiếng Việt kiểu Telex, chỉ Unicode, gọn nhẹ.").foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
            }

            Section {
                Toggle("Gõ tiếng Việt", isOn: $model.vietnamese)
                LabeledContent {
                    KeyRecorder(status: model.switchKey) { model.recordSwitchKey($0) }
                } label: {
                    Described("Phím chuyển Việt/Anh", "Có thể chỉ dùng phím bổ trợ, ví dụ ⌃⇧.")
                }
                Toggle("Phát âm thanh khi chuyển", isOn: $model.beep)
                Picker("Biểu tượng trên thanh menu", selection: $model.menuBarIcon) {
                    Text("Vi / En").tag(0)
                    Text("Chỉ khi gõ tiếng Việt").tag(1)
                    Text("Ẩn").tag(2)
                }
            }

            Section("Khởi động") {
                Toggle("Mở khi đăng nhập", isOn: $model.openAtLogin)
            }

            Section {
                LabeledContent {
                    if model.accessibility {
                        Label("Đã bật", systemImage: "checkmark.circle.fill")
                            .foregroundStyle(.green)
                            .labelStyle(.titleAndIcon)
                    } else {
                        Button("Mở Cài đặt hệ thống…") { openAccessibilitySettings() }
                    }
                } label: {
                    Described("Trợ năng", "Cần để đọc phím và gõ chữ vào mọi ứng dụng.")
                }
            } header: {
                Text("Quyền")
            } footer: {
                Text("Khi một ứng dụng bật Nhập bảo mật (ví dụ ô mật khẩu), macOS chặn mọi bộ gõ, kể cả OpenTelex.")
                    .font(.callout).foregroundStyle(.secondary)
            }

            Section {
                HStack {
                    Spacer()
                    Button("Khôi phục cài đặt mặc định…") { confirmReset = true }
                }
            }
        }
        .onReceive(timer) { _ in model.refreshAccessibility() }
        .confirmationDialog("Đặt lại mọi cài đặt về mặc định?", isPresented: $confirmReset) {
            Button("Đặt lại", role: .destructive) { model.resetToDefaults() }
        } message: {
            Text("Những gì đã học về cách bạn gõ vẫn được giữ.")
        }
    }

    private func openAccessibilitySettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }
}

// MARK: - Kiểu gõ

private struct TypingPane: View {
    @ObservedObject var model: SettingsModel
    @State private var sample = ""
    @State private var keys = ""
    @FocusState private var sampleFocused: Bool

    var body: some View {
        Form {
            Section {
                Picker(selection: $model.inputType) {
                    ForEach(InputType.allCases) { Text($0.title).tag($0) }
                } label: {
                    Described("Kiểu gõ", model.inputType.detail)
                }
                Picker("Vị trí dấu", selection: $model.modernTone) {
                    Text("hoà, thuý (mới)").tag(true)
                    Text("hòa, thúy (cũ)").tag(false)
                }
            }

            Section("Chính tả") {
                Toggle(isOn: $model.spellCheck) {
                    Described("Chỉ bỏ dấu cho âm tiết tiếng Việt hợp lệ", "“text” không thành “tẽt”, “class” không thành “clá”.")
                }
                Toggle(isOn: $model.restoreInvalid) {
                    Described("Trả lại phím đã gõ khi từ không hợp lệ", "Gõ xong một từ không phải tiếng Việt thì hiện đúng các phím đã gõ.")
                }
                .disabled(!model.spellCheck)
                Toggle("Cho phép phụ âm z, f, w, j", isOn: $model.allowZFWJ)
                    .disabled(!model.spellCheck)
                Toggle("Viết hoa chữ cái đầu câu", isOn: $model.upperFirst)
            }

            Section("Tạm tắt cho một từ") {
                Toggle(isOn: $model.tempOffSpelling) {
                    Described("Bấm ⌃ để tạm tắt kiểm tra chính tả", "Chỉ cho từ đang gõ.")
                }
                Toggle(isOn: $model.tempOffEngine) {
                    Described("Bấm ⌘ để tạm tắt bỏ dấu", "Chỉ cho từ đang gõ.")
                }
            }

            Section("Gõ thử") {
                TextField("Gõ thử ở đây", text: $sample, axis: .vertical)
                    .lineLimit(2...4)
                    .textFieldStyle(.plain)
                    .font(.title3)
                    .focused($sampleFocused)
                    .onChange(of: sampleFocused) { _, on in vRecordTypedKeys = on ? 1 : 0 }
                    .onChange(of: sample) { _, _ in keys = TypedKeys() }
                    .onDisappear { vRecordTypedKeys = 0 }
                HStack {
                    Text("Phím đã gõ: \(keys.isEmpty ? "—" : keys)")
                        .font(.system(.callout, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.head)
                    Spacer()
                    Button("Xoá") {
                        sample = ""
                        ClearTypedKeys()
                        keys = ""
                    }
                }
            }
        }
    }
}

// MARK: - Tự sửa lỗi

private struct AutocorrectPane: View {
    @ObservedObject var model: SettingsModel
    @State private var confirmForget = false

    var body: some View {
        Form {
            Section {
                Toggle(isOn: $model.autoCorrect) {
                    Described("Tự sửa lỗi gõ", "Khi bấm cách, sửa từ gõ trượt một phím: “nguwowf” → “người”, “chuqa” → “chưa”.")
                }
                Toggle(isOn: $model.regionalSpelling) {
                    Described("Sửa lỗi phát âm vùng miền", "Theo từ đứng cạnh: “nàm việc” → “làm việc”, “xinh viên” → “sinh viên”.")
                }
                Toggle(isOn: $model.keepEnglish) {
                    Described("Giữ nguyên từ tiếng Anh", "“deploy”, “review”, “test” giữa câu tiếng Việt không bị bỏ dấu. “Did you”, “my car” nhận ra theo từ đứng cạnh.")
                }
            } footer: {
                Text("Bấm ⌫ hai lần ngay sau một từ vừa được sửa để trả lại đúng như đã gõ.")
                    .font(.callout).foregroundStyle(.secondary)
            }

            Section {
                Toggle(isOn: $model.learn) {
                    Described("Học từ cách bạn gõ", "Một lỗi bạn sửa lại vài lần sẽ được tự sửa. Một từ bạn bấm ⌫⌫ để trả lại hai lần sẽ được để nguyên, kể cả tên riêng như “kaya”.")
                }
            } footer: {
                Text("Chỉ lưu trên máy này, từng từ một, không lưu câu bạn gõ. Không học từ có chữ số hay ký hiệu.")
                    .font(.callout).foregroundStyle(.secondary)
            }

            Section("Đã học") {
                if model.learned.isEmpty {
                    Text("Chưa học được gì").foregroundStyle(.secondary)
                } else {
                    ForEach(model.learned) { entry in
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(entry.title).font(.body.monospaced())
                                Text(entry.detail).font(.callout).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button("Quên") { model.forget(entry) }
                        }
                    }
                    HStack {
                        Spacer()
                        Button("Xoá tất cả…") { confirmForget = true }
                    }
                }
            }
        }
        .onAppear { model.reloadLearned() }
        .confirmationDialog("Quên mọi thứ đã học?", isPresented: $confirmForget) {
            Button("Quên tất cả", role: .destructive) { model.forget(nil) }
        } message: {
            Text("Gồm cả thói quen gõ và những từ có trong hai thứ tiếng.")
        }
    }
}

// MARK: - Ứng dụng

private struct AppsPane: View {
    @ObservedObject var model: SettingsModel
    @State private var filter = ""
    @State private var confirmForget = false
    @State private var showAll = false
    /// A form builds every row at once: a long list starts short.
    private static let few = 8

    private var shown: [RememberedEntry] {
        let q = filter.trimmingCharacters(in: .whitespaces).lowercased()
        return model.remembered.filter { q.isEmpty || "\($0.title) \($0.appName) \($0.bundleId)".lowercased().contains(q) }
    }

    var body: some View {
        let shown = self.shown
        let rows = showAll || !filter.isEmpty || shown.count <= Self.few + 2 ? shown : Array(shown.prefix(Self.few))
        Form {
            Section {
                Toggle(isOn: $model.rememberPerApp) {
                    Described("Nhớ chế độ gõ theo ứng dụng", "Khi bạn chuyển Việt/Anh, OpenTelex nhớ lại cho ứng dụng đang mở và tự trở lại chế độ đó khi bạn quay về.")
                }
                Toggle(isOn: $model.rememberPerSite) {
                    Described("Nhớ theo trang web", "Safari, Chrome, Arc, Edge, Brave. Firefox chỉ nhớ theo ứng dụng.")
                }
                .disabled(!model.rememberPerApp)
            }

            Section {
                if model.remembered.isEmpty {
                    Text("Chưa nhớ ứng dụng hay trang web nào.").foregroundStyle(.secondary)
                } else {
                    if model.remembered.count > 4 {
                        HStack(spacing: 6) {
                            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                            TextField("Tìm", text: $filter, prompt: Text("Tìm ứng dụng hoặc trang web"))
                                .textFieldStyle(.plain)
                                .labelsHidden()
                            if !filter.isEmpty {
                                Button { filter = "" } label: {
                                    Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary)
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel("Xoá tìm kiếm")
                            }
                        }
                    }
                    ForEach(rows) { entry in
                        RememberedRow(entry: entry, model: model)
                    }
                    if rows.count < shown.count {
                        Button("Hiện tất cả (\(shown.count))") { showAll = true }
                    }
                    if shown.isEmpty {
                        Text("Không có mục nào khớp “\(filter)”.").foregroundStyle(.secondary)
                    }
                }
            } header: {
                Text("Đã nhớ")
            } footer: {
                if !model.remembered.isEmpty {
                    HStack {
                        Spacer()
                        Button("Quên tất cả…") { confirmForget = true }
                    }
                }
            }

            Section {
                ForEach(model.excludedApps, id: \.self) { id in
                    HStack(spacing: 10) {
                        AppIcon(bundleId: id)
                        Text(AppInfo.name(id))
                        Spacer()
                        Button("Bỏ") { model.setExcluded(id, false) }
                    }
                }
                Button("Thêm ứng dụng…") { model.chooseExcludedApp() }
            } header: {
                Text("Tắt OpenTelex trong")
            } footer: {
                Text("Trong các ứng dụng này OpenTelex tắt hẳn: không gõ tiếng Việt, không tự sửa tiếng Anh, phím chuyển Vi/En cũng đi qua nguyên vẹn. Máy ảo và ứng dụng điều khiển máy khác (VMware, Parallels, Continuo…) luôn được tắt sẵn.")
                    .font(.callout).foregroundStyle(.secondary)
            }
        }
        .confirmationDialog("Quên mọi ứng dụng và trang web đã nhớ?", isPresented: $confirmForget) {
            Button("Quên tất cả", role: .destructive) { model.forgetRemembered(nil) }
        }
        .onAppear { model.reloadRemembered() }
    }
}

private struct RememberedRow: View {
    let entry: RememberedEntry
    @ObservedObject var model: SettingsModel

    var body: some View {
        HStack(spacing: 10) {
            AppIcon(bundleId: entry.bundleId)
            VStack(alignment: .leading, spacing: 1) {
                Text(entry.title)
                Text(entry.host == nil ? "Cả ứng dụng" : entry.appName)
                    .font(.callout).foregroundStyle(.secondary)
            }
            Spacer()
            Picker("", selection: Binding(get: { entry.vietnamese }, set: { model.setRemembered(entry, $0) })) {
                Text("Tiếng Việt").tag(true)
                Text("English").tag(false)
            }
            .labelsHidden()
            .fixedSize()
            Button("Quên") { model.forgetRemembered(entry) }
        }
        .contextMenu { Button("Quên") { model.forgetRemembered(entry) } }
    }
}

private struct AppIcon: View {
    let bundleId: String
    var body: some View {
        Image(nsImage: AppInfo.icon(bundleId))
            .resizable()
            .frame(width: 22, height: 22)
    }
}

/// What the system says of an app. Asking again for every row, sort and redraw made the pane
/// slow: kept until the settings window is opened again (apps come and go).
@MainActor
enum AppInfo {
    private static var urls: [String: URL?] = [:]
    private static var names: [String: String] = [:]
    private static var icons: [String: NSImage] = [:]

    static func forget() {
        urls = [:]
        names = [:]
        icons = [:]
    }

    static func url(_ id: String) -> URL? {
        if let known = urls[id] { return known }
        let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id)
        urls.updateValue(url, forKey: id)
        return url
    }

    static func name(_ id: String) -> String {
        if let known = names[id] { return known }
        let name = url(id).map { FileManager.default.displayName(atPath: $0.path).replacingOccurrences(of: ".app", with: "") } ?? id
        names[id] = name
        return name
    }

    static func icon(_ id: String) -> NSImage {
        if let known = icons[id] { return known }
        let icon = url(id).map { NSWorkspace.shared.icon(forFile: $0.path) }
            ?? NSImage(systemSymbolName: "app.dashed", accessibilityDescription: nil) ?? NSImage()
        icons[id] = icon
        return icon
    }
}

// MARK: - Tương thích

private struct CompatPane: View {
    @ObservedObject var model: SettingsModel

    var body: some View {
        Form {
            Section {
                Toggle(isOn: $model.fixSuggestions) {
                    Described("Sửa lỗi gợi ý trên thanh địa chỉ", "Ngăn Safari, Chrome và Spotlight tự điền làm mất hoặc lặp chữ.")
                }
                Toggle(isOn: $model.fixChromium) {
                    Described("Cách sửa riêng cho Chrome, Edge, Arc", "Chọn chữ rồi gõ đè thay vì xoá lùi.")
                }
                .disabled(!model.fixSuggestions)
            }
            Section {
                Toggle(isOn: $model.layoutCompat) {
                    Described("Theo vị trí phím", "Dùng khi bố cục bàn phím là Dvorak hoặc Colemak.")
                }
                Toggle("Tắt khi dùng bộ gõ khác của macOS", isOn: $model.offWithOtherInputSource)
                Toggle(isOn: $model.stepByStep) {
                    Described("Gửi từng phím", "Chậm hơn một chút; dùng khi một ứng dụng hay mất chữ.")
                }
            }
        }
    }
}

// MARK: - Giới thiệu

private struct AboutPane: View {
    @ObservedObject var model: SettingsModel
    @State private var now = Date()

    var body: some View {
        Form {
            Section {
                VStack(spacing: 6) {
                    Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 96, height: 96)
                    Text("OpenTelex").font(.title2.weight(.semibold))
                    Text("Phiên bản \(Bundle.main.shortVersion) (\(Bundle.main.buildNumber))").foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
            }

            Section("Cập nhật") {
                Toggle("Tự động kiểm tra bản cập nhật", isOn: $model.checkUpdates)
                LabeledContent {
                    Button("Kiểm tra ngay") { model.checkForUpdatesNow() }
                } label: {
                    Described("Kiểm tra cập nhật", lastChecked)
                }
                LabeledContent("Ghi chú phát hành") {
                    Button("Xem") { NSWorkspace.shared.open(URL(string: "https://github.com/hieudvu/OpenTelex/releases")!) }
                }
            }

            Section("Thông tin") {
                LabeledContent("Mã nguồn") {
                    Link("github.com/hieudvu/OpenTelex", destination: URL(string: "https://github.com/hieudvu/OpenTelex")!)
                }
                LabeledContent("Giấy phép") {
                    Text("GPL-3.0, dựa trên OpenKey của Mai Vũ Tuyên").multilineTextAlignment(.trailing)
                }
                LabeledContent("Dữ liệu từ") {
                    Text("FrequencyWords, wordfreq (CC BY-SA 4.0), Tatoeba (CC BY 2.0 FR)").multilineTextAlignment(.trailing)
                }
            }
        }
        .onReceive(Timer.publish(every: 30, on: .main, in: .common).autoconnect()) { now = $0 }
    }

    /// "Kiểm tra lần cuối hôm nay lúc 09:12", "… hôm qua lúc 21:40", "… 18/11 lúc 08:05"
    private var lastChecked: String {
        guard let last = model.lastUpdateCheck else { return "Tìm bản mới hơn và đề nghị cài." }
        let cal = Calendar.current
        let time = last.formatted(Date.FormatStyle(date: .omitted, time: .shortened).locale(Locale(identifier: "vi_VN")))
        let day: String
        if cal.isDateInToday(last) { day = "hôm nay" }
        else if cal.isDateInYesterday(last) { day = "hôm qua" }
        else { day = last.formatted(.dateTime.day().month(.twoDigits).locale(Locale(identifier: "vi_VN"))) }
        _ = now
        return "Kiểm tra lần cuối \(day) lúc \(time)"
    }
}

extension Bundle {
    var shortVersion: String { object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "" }
    var buildNumber: String { object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "" }
}
