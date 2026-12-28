import SwiftUI

/// Keep plain dashboard controls in the keyboard focus chain, including
/// when the system normally limits Tab to text fields and lists.
struct DashboardButtonStyle: PrimitiveButtonStyle {
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        Button(configuration)
            .buttonStyle(.plain)
            .focusable(enabled)
            .onKeyPress(keys: [.return, .space], phases: .down) { press in
                guard enabled, press.modifiers.intersection([.command, .control, .option, .shift]).isEmpty
                else { return .ignored }
                configuration.trigger()
                return .handled
            }
    }
}

/// The dashboard: one column per connected service, or a prompt to connect one.
struct ExpandedView: View {
    let store: LimitsStore
    let model: PanelModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @FocusState private var firstControlFocused: Bool
    @State private var motion: ProviderMotion?
    @State private var pendingSteps: [Int] = []

    static let navigationWidth: CGFloat = 24


    static let columnPadding: CGFloat = 18
    static let meterSpacing: CGFloat = 10
    /// The longest reset caption's width. A column fits two of these side by side, the
    /// grid of the tiles, which leaves each meter row room for its value and a countdown
    /// on one line.
    static let meterWidth: CGFloat = {
        let caption = NSAttributedString(
            string: LimitWindow.longestResetText.uppercased(),
            attributes: [.font: AppFont.ns(DashboardStyle.meterCaptionSize), .kern: DashboardStyle.captionTracking]
        )
        return ceil(caption.size().width) + 4
    }()

    var body: some View {
        // Countdowns, "UPDATED …" and expired windows must advance between data refreshes.
        TimelineView(ResetTicks(resets: resetDates)) { context in
            VStack(spacing: 0) {
                header

                divider.frame(height: 1).padding(.horizontal, 18)

                if store.enabledServices.isEmpty {
                    ConnectPrompt(store: store)
                } else {
                    providers(now: context.date)
                }
            }
        }
        .onAppear {
            reconcileProviders()
            if model.keyboardPresented { firstControlFocused = true }
            store.refreshActivity(ifOlderThan: 60)
        }
        .onKeyPress(keys: [.leftArrow, .rightArrow]) { press in
            guard press.modifiers.intersection([.control, .command, .option, .shift]).isEmpty,
                  visibleCount < store.enabledServices.count else { return .ignored }
            move(press.key == .leftArrow ? -1 : 1)
            return .handled
        }
        .onChange(of: store.enabledServices) { reconcileProviders() }
        .onChange(of: model.visibleProviders) { cancelMotion() }
        .onChange(of: model.dashboardWidth) { cancelMotion() }
        .onChange(of: reduceMotion) { if reduceMotion { cancelMotion() } }
        // Height follows the content; the panel controller sizes the window to it.
        .frame(maxWidth: .infinity)
        .fixedSize(horizontal: false, vertical: true)
        .foregroundStyle(.white)
        .dashboardSurface(isSnowing: store.showsHolidayDecor)
        // Lies on the outside of the top edge; the panel keeps room for it above the dashboard.
        .overlay(alignment: .top) {
            if store.showsHolidayDecor {
                SnowDrift().snowColored()
                    .frame(height: SnowDrift.height)
                    .padding(.horizontal, DashboardStyle.cornerRadius)
                    .offset(y: -SnowDrift.height)
            }
        }
    }

    private var hasActivityCharts: Bool {
        store.git.isConnected || store.enabledServices.contains { $0.kind == .balance || !$0.usesProviderConnection }
    }

    private var visibleCount: Int {
        min(max(1, model.visibleProviders), store.enabledServices.count)
    }

    private var firstIndex: Int {
        let services = store.enabledServices
        guard let first = model.firstProvider else { return 0 }
        if let index = services.firstIndex(of: first) { return index }
        if let oldIndex = model.previousProviders.firstIndex(of: first) {
            let order = model.previousProviders
            for offset in 1..<order.count {
                if let index = services.firstIndex(of: order[(oldIndex + offset) % order.count]) { return index }
            }
        }
        return 0
    }

    private func reconcileProviders() {
        cancelMotion()
        model.firstProvider = store.enabledServices.indices.contains(firstIndex) ? store.enabledServices[firstIndex] : nil
        model.previousProviders = store.enabledServices
    }

    private func cancelMotion() {
        motion = nil
        pendingSteps.removeAll()
    }

    private func move(_ step: Int) {
        let services = store.enabledServices
        guard visibleCount < services.count else { return }
        if motion != nil {
            pendingSteps.append(step)
            return
        }
        let current = firstIndex
        let target = (current + step + services.count) % services.count
        if reduceMotion {
            model.firstProvider = services[target]
        } else {
            motion = ProviderMotion(step: step, target: services[target])
        }
    }

    private func finish(_ completed: ProviderMotion) {
        guard motion?.id == completed.id else { return }
        model.firstProvider = completed.target
        motion = nil
        if !pendingSteps.isEmpty { move(pendingSteps.removeFirst()) }
    }

    @ViewBuilder
    private func providers(now: Date) -> some View {
        let all = store.enabledServices
        let showsGraphs = hasActivityCharts && store.activity.isExpanded
        let showsGit = store.git.isConnected && store.activity.showsGit
        if visibleCount == all.count {
            dashboardLimits(all, now: now)
            if hasActivityCharts { ActivityControls(store: store) }
            if showsGraphs {
                if showsGit {
                    GitSection(store: store, width: model.dashboardWidth)
                } else {
                    ActivitySection(store: store, services: all)
                }
            }
        } else {
            let width = max(1, model.dashboardWidth - 2 * Self.navigationWidth)
            let stride = (width + 1) / CGFloat(visibleCount)
            let start = (firstIndex + (motion?.step == -1 ? -1 : 0) + all.count) % all.count
            let count = visibleCount + (motion == nil ? 0 : 1)
            let services = (0..<count).map { all[(start + $0) % all.count] }
            let trackWidth = stride * CGFloat(count) - 1
            ProviderSlide(stride: stride, motion: motion, onFinish: finish) { offset in
                VStack(spacing: 0) {
                    providerViewport(width: width, offset: offset) {
                        dashboardLimits(services, now: now)
                            .frame(width: trackWidth)
                    }
                    if hasActivityCharts { ActivityControls(store: store) }
                    if showsGraphs && showsGit {
                        // Covers every provider, so it stays put while the cards slide.
                        GitSection(store: store, width: width)
                    } else if showsGraphs {
                        providerViewport(width: width, offset: offset) {
                            ActivitySection(store: store, services: services)
                                .frame(width: trackWidth)
                        }
                    }
                }
            }
            .padding(.horizontal, Self.navigationWidth)
            .overlay(alignment: .leading) { navigationButton(-1) }
            .overlay(alignment: .trailing) { navigationButton(1) }
        }
    }

    private func providerViewport<Content: View>(
        width: CGFloat, offset: CGFloat, @ViewBuilder content: () -> Content
    ) -> some View {
        content()
            .offset(x: offset)
            .frame(width: width, alignment: .leading)
            .clipped()
            .contentShape(Rectangle())
            .allowsHitTesting(motion == nil)
            .accessibilityHidden(motion != nil)
    }

    private func navigationButton(_ step: Int) -> some View {
        let label = step == 1 ? "Next provider" : "Previous provider"
        return Button {
            move(step)
        } label: {
            Image(systemName: step == 1 ? "chevron.right" : "chevron.left")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(DashboardStyle.caption)
                .frame(width: Self.navigationWidth)
                .frame(maxHeight: .infinity)
                .contentShape(Rectangle())
        }
        .buttonStyle(DashboardButtonStyle())
        .help(label)
        .accessibilityLabel(label)
    }

    private func dashboardLimits(_ services: [Service], now: Date) -> some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                ForEach(Array(services.enumerated()), id: \.element) { index, service in
                    if index > 0 {
                        divider.frame(width: 1).frame(maxHeight: .infinity).padding(.vertical, 14)
                    }
                    serviceDashboard(service, state: store.state(for: service), now: now)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            FoldedMetersRow(store: store, services: services)
        }
    }

    private var resetDates: [Date] {
        store.enabledServices.flatMap { service -> [Date] in
            guard let snapshot = store.state(for: service).snapshot else { return [] }
            let cloud = store.details[service]?.cloudCredits?.expiresAt
            return snapshot.resetDates + [cloud].compactMap { $0 }
                + (store.details[service]?.provider?.quotas.compactMap { $0.window.resetsAt } ?? [])
        }
    }

    private var divider: some View {
        Rectangle().fill(Color.white.opacity(0.08))
    }

    static let headerSpacing: CGFloat = 9
    static let headerPadding: CGFloat = 18
    static let headerButtonSize: CGFloat = 27
    fileprivate static let appGlyphSize: CGFloat = 28
    fileprivate static let appNameSize: CGFloat = 13
    fileprivate static let appNameTracking: CGFloat = 1.2
    private static let appCaption = "AI USAGE MONITOR"

    fileprivate static let versionSize: CGFloat = 8
    fileprivate static let versionGap: CGFloat = 5
    /// "v0.6.0" next to the app name, so a screenshot tells which version it is. Empty
    /// when the bundle has no version (e.g. `swift test`).
    static let versionText: String = {
        guard let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
              !version.isEmpty
        else { return "" }
        return "v\(version)"
    }()

    /// Width the header needs with the `primeTime` badge in its middle, clear of the
    /// titles and the buttons by two spacings, and with the update and snowflake buttons when they show.
    /// The panel widens to it when the columns alone are narrower.
    static func headerWidth(
        primeTime: PrimeTimeNotice?, updateButton: Bool = false, holidayButton: Bool = false
    ) -> CGFloat {
        var name = textWidth("LIMITA", font: AppFont.ns(appNameSize), tracking: appNameTracking)
        if !versionText.isEmpty {
            name += versionGap + textWidth(versionText, font: AppFont.ns(versionSize), tracking: DashboardStyle.captionTracking)
        }
        let titles = max(
            name,
            textWidth(appCaption, font: AppFont.ns(DashboardStyle.captionSize), tracking: DashboardStyle.captionTracking)
        )
        let left = appGlyphSize + headerSpacing + titles
        let buttons: CGFloat = 5 + (updateButton ? 1 : 0) + (holidayButton ? 1 : 0)
        let right = buttons * headerButtonSize + (buttons - 1) * headerSpacing
        guard let primeTime else { return 2 * headerPadding + left + headerSpacing + right }
        // Centered on the panel, so each half holds the wider of the two sides.
        return 2 * headerPadding + 2 * max(left, right) + PrimeTimeBadge.width(primeTime) + 4 * headerSpacing
    }

    static func textWidth(_ text: String, font: NSFont, tracking: CGFloat) -> CGFloat {
        ceil(NSAttributedString(string: text, attributes: [.font: font, .kern: tracking]).size().width) + 2
    }

    /// Titles on the left and buttons on the right. The prime-time badge sits in the
    /// middle of the panel, whatever the two sides' widths.
    private var header: some View {
        HStack(spacing: Self.headerSpacing) {
            AppTitle(caption: Self.appCaption)

            Spacer(minLength: 0)

            if let release = store.updater.available {
                UpdateButton(updater: store.updater, release: release)
            }

            Button {
                store.hoverEnabled.toggle()
            } label: {
                ZStack {
                    Circle().fill(Color.white.opacity(0.08))
                    HoverPillGlyph(crossedOut: !store.hoverEnabled)
                }
                .frame(width: Self.headerButtonSize, height: Self.headerButtonSize)
            }
            .buttonStyle(DashboardButtonStyle())
            .focused($firstControlFocused)
            .help(store.hoverEnabled ? "Turn off the hover pill" : "Turn on the hover pill")
            .accessibilityLabel(store.hoverEnabled ? "Turn off hover pill" : "Turn on hover pill")

            Button {
                store.floatingEnabled.toggle()
            } label: {
                ZStack {
                    Circle().fill(Color.white.opacity(0.08))
                    FloatingWindowGlyph(crossedOut: !store.floatingEnabled)
                }
                .frame(width: Self.headerButtonSize, height: Self.headerButtonSize)
            }
            .buttonStyle(DashboardButtonStyle())
            .help(store.floatingEnabled ? "Unpin the floating window" : "Pin as a floating window")
            .accessibilityLabel(store.floatingEnabled ? "Unpin floating window" : "Pin as floating window")

            Button {
                store.showsMenuBarIcon.toggle()
            } label: {
                ZStack {
                    Circle().fill(Color.white.opacity(0.08))
                    MenuBarIconGlyph(crossedOut: !store.showsMenuBarIcon)
                }
                .frame(width: Self.headerButtonSize, height: Self.headerButtonSize)
            }
            .buttonStyle(DashboardButtonStyle())
            .accessibilityLabel(store.showsMenuBarIcon ? "Hide menu bar icon" : "Show menu bar icon")

            if store.isHolidaySeason {
                Button {
                    store.holidayDecorEnabled.toggle()
                } label: {
                    ZStack {
                        Circle().fill(Color.white.opacity(0.08))
                        HolidayGlyph(crossedOut: !store.holidayDecorEnabled)
                    }
                    .frame(width: Self.headerButtonSize, height: Self.headerButtonSize)
                }
                .buttonStyle(DashboardButtonStyle())
                .help(store.holidayDecorEnabled ? "Turn off the holiday look" : "Turn on the holiday look")
                .accessibilityLabel(store.holidayDecorEnabled ? "Turn off holiday look" : "Turn on holiday look")
            }

            // Settings stay reachable here while the menu-bar icon is hidden.
            Button {
                store.onOpenSettings?(nil)
            } label: {
                ZStack {
                    Circle().fill(Color.white.opacity(0.08))
                    Image(systemName: "gearshape.fill")
                        .font(.system(size: 11, weight: .bold))
                }
                .frame(width: Self.headerButtonSize, height: Self.headerButtonSize)
            }
            .buttonStyle(DashboardButtonStyle())
            .help("Settings (⌘,)")
            .accessibilityLabel("Settings")

            if !store.enabledServices.isEmpty {
                Button {
                    store.refresh(live: true)
                } label: {
                    ZStack {
                        Circle().fill(Color.white.opacity(0.08))
                        if store.isRefreshing {
                            ProgressView().controlSize(.mini).tint(.white)
                        } else {
                            Image(systemName: "arrow.clockwise")
                                .font(.system(size: 10, weight: .bold))
                        }
                    }
                    .frame(width: Self.headerButtonSize, height: Self.headerButtonSize)
                }
                .buttonStyle(DashboardButtonStyle())
                .disabled(store.isRefreshing)
                .accessibilityLabel("Refresh")
            }
        }
        .padding(.horizontal, Self.headerPadding)
        .padding(.vertical, 10)
        .overlay {
            if let notice = store.primeTimeNotice {
                GeometryReader { geometry in
                    // The spelled-out update button grows left over the header; where it
                    // would reach the badge, the badge steps aside until it folds back.
                    let covered = store.updater.isAnnouncing && store.updater.available.map {
                        Self.announcementCoversBadge(
                            notice, version: $0.version, headerWidth: geometry.size.width,
                            buttonsAfterUpdate: (store.enabledServices.isEmpty ? 4 : 5) + (store.isHolidaySeason ? 1 : 0)
                        )
                    } == true
                    PrimeTimeBadge(notice: notice)
                        .opacity(covered ? 0 : 1)
                        .animation(.easeInOut(duration: 0.25), value: covered)
                        .frame(width: geometry.size.width, height: geometry.size.height)
                }
            }
        }
    }

    /// Whether the spelled-out update button ("LIMITA x.y.z IS OUT · CLICK TO UPDATE"),
    /// which grows left from the ⤓ button, would reach the badge centred in a header
    /// `headerWidth` wide. `buttonsAfterUpdate` are the round buttons right of ⤓.
    static func announcementCoversBadge(
        _ notice: PrimeTimeNotice, version: String, headerWidth: CGFloat, buttonsAfterUpdate: Int
    ) -> Bool {
        let font = AppFont.ns(DashboardStyle.captionSize)
        let text = max(
            textWidth("LIMITA \(version) IS OUT", font: font, tracking: DashboardStyle.captionTracking),
            textWidth("CLICK TO UPDATE", font: font, tracking: DashboardStyle.captionTracking)
        )
        // Its paddings, the gap and the glyph, as in `UpdateButton.announcement`.
        let capsule = 14 + text + 10 + headerButtonSize + 4
        // The capsule's round end sits 4 pt right of the ⤓ button.
        let right = headerWidth - headerPadding - CGFloat(buttonsAfterUpdate) * (headerButtonSize + headerSpacing) + 4
        let badgeRight = (headerWidth + PrimeTimeBadge.width(notice)) / 2
        return right - capsule < badgeRight + headerSpacing
    }

    // MARK: - Service column

    private func serviceDashboard(_ service: Service, state: ServiceState, now: Date) -> some View {
        VStack(alignment: .leading, spacing: 11) {
            // Name on the left, how fresh the data is on the right. The meter titles
            // already say "used" or "left".
            HStack(spacing: 8) {
                ServiceBadge(service: service)

                HStack(spacing: 6) {
                    Text([service.displayName, store.details[service]?.plan].compactMap { $0 }.joined(separator: " "))
                        .font(.app(14))
                        .lineLimit(1)
                        .minimumScaleFactor(0.82)
                    LevelDot(state: state, now: now)
                }

                Spacer(minLength: 8)

                VStack(alignment: .trailing, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(statusLabel(state))
                            .caption()
                        providerMenu(service)
                    }
                    if let snapshot = state.snapshot {
                        Text("UPDATED \(Self.updatedText(snapshot.capturedAt, now: now).uppercased())")
                            .caption(faint: true)
                    }
                }
                .lineLimit(1)
            }
            // Same height in every column, so the meters line up.
            .frame(height: 36)

            if let message = store.setupMessage, message.service == service {
                SetupMessage(text: message.text) { store.setupMessage = nil }
            } else if let snapshot = state.snapshot, let provider = store.details[service]?.provider {
                let history = provider.history
                let summary = history?.summary(at: now, for: service)
                if let balance = snapshot.balance {
                    providerBalance(balance, totalCredits: provider.totalCredits, service: service,
                                    history: history, summary: summary, stale: state.isStale)
                }
                ForEach(Array(provider.quotas.enumerated()), id: \.offset) { _, quota in
                    metric(quota.name, service: service, window: quota.window, color: DashboardStyle.accent(for: service),
                           stale: state.isStale, now: now)
                }
                var providerRows: [DetailRow] {
                    if let history, let summary, provider.metrics.isEmpty {
                        return Self.providerSpendRows(summary, currency: history.currency)
                    }
                    return provider.metrics.sorted(by: { $0.key < $1.key }).map { DetailRow(label: $0.key, value: $0.value) }
                }
                detailTiles(providerRows)
                if let notice = provider.notice { Text(notice).caption().fixedSize(horizontal: false, vertical: true) }
                if let error = store.liveErrors[service] { ErrorLine(text: error) }
            } else if let snapshot = state.snapshot, let balance = snapshot.balance {
                creditMeter(Self.balanceMeter(balance), service: service, stale: state.isStale)

                detailTiles(Self.balanceRows(balance))

                if let error = store.liveErrors[service] {
                    ErrorLine(text: error)
                }
            } else if let snapshot = state.snapshot {
                meterRows(service: service, snapshot: snapshot, stale: state.isStale, now: now)

                detailTiles(Self.detailRows(for: service, details: store.details[service] ?? AccountDetails()))

                if let event = store.resets.event(for: service, now: now) {
                    ResetLine(event: event, now: now)
                }

                if let error = store.liveErrors[service] {
                    ErrorLine(text: error)
                }
            } else {
                Text(store.liveErrors[service] ?? state.unavailableReason ?? "No data")
                    .font(.app(DashboardStyle.valueSize))
                    .foregroundStyle(DashboardStyle.caption)
                    .lineLimit(4)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, Self.columnPadding)
        .padding(.vertical, 13)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func providerMenu(_ service: Service) -> some View {
        Menu {
            Button("Disconnect", role: .destructive) { store.disconnect(service) }
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 10, weight: .semibold))
                .foregroundStyle(DashboardStyle.caption)
                .frame(width: 19, height: 19)
                .background(.white.opacity(0.07), in: Circle())
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel("Options for \(service.displayName)")
        .help("Options for \(service.displayName)")
    }

    /// "just now" for fresh data. The timeline tick can predate a just-fetched snapshot,
    /// which would otherwise read "in 0 seconds".
    static func updatedText(_ capturedAt: Date, now: Date) -> String {
        now.timeIntervalSince(capturedAt) < 10 ? "just now" : capturedAt.relativeText(to: now)
    }

    private func statusLabel(_ state: ServiceState) -> String {
        if state.snapshot == nil { return "NO DATA" }
        return state.isStale ? "STALE DATA" : "LIVE DATA"
    }

    /// Empty space between the meters' rows.
    static let rowSpacing: CGFloat = 16

    /// One row per meter: the plan's windows, the per-model ones, then the credits. The
    /// per-model ones, the credits and a 5-hour window the plan does not have can be
    /// folded into capsules in the activity toggle's line.
    private func meterRows(service: Service, snapshot: LimitSnapshot, stale: Bool, now: Date) -> some View {
        let soft = DashboardStyle.accent(for: service).opacity(0.72)
        let rows: [(fold: String?, meter: MeterView)] = [
            (Self.fiveHourFold(snapshot), fiveHourMetric(service: service, snapshot: snapshot, stale: stale, now: now)),
            (nil, sevenDayMetric(service: service, snapshot: snapshot, stale: stale, now: now)),
        ]
            + snapshot.scoped.map {
                ($0.name.uppercased(), scopedMetric($0, service: service, soft: soft, stale: stale, now: now))
            }
            + Self.creditMeters(for: service, details: store.details[service] ?? AccountDetails(), now: now).map {
                ($0.title, creditMeter($0, service: service, stale: stale))
            }
        let shown = rows.filter { row in row.fold.map { !store.isCollapsed($0, of: service) } ?? true }
        return VStack(alignment: .leading, spacing: Self.rowSpacing) {
            ForEach(shown.indices, id: \.self) { index in
                let row = shown[index]
                if let fold = row.fold {
                    row.meter.collapsible { store.setCollapsed(true, fold, of: service) }
                } else {
                    row.meter
                }
            }
        }
    }

    /// The folded meters' capsules, one per name: Fable's 5-hour and weekly windows fold
    /// together. Only meters the service reported count.
    static func foldedMeters(service: Service, store: LimitsStore) -> [String] {
        guard let snapshot = store.state(for: service).snapshot else { return [] }
        let names = [fiveHourFold(snapshot)].compactMap { $0 } + snapshot.scoped.map { $0.name.uppercased() }
            + creditMeters(for: service, details: store.details[service] ?? AccountDetails(), now: Date()).map(\.title)
        var folded: [String] = []
        for name in names where store.isCollapsed(name, of: service) && !folded.contains(name) {
            folded.append(name)
        }
        return folded
    }

    /// Only a plan without a 5-hour limit can fold that meter: a real limit stays in view.
    static func fiveHourFold(_ snapshot: LimitSnapshot) -> String? {
        snapshot.hasNoFiveHourLimit ? "5 HOURS" : nil
    }

    private func fiveHourMetric(service: Service, snapshot: LimitSnapshot, stale: Bool, now: Date) -> MeterView {
        if snapshot.hasNoFiveHourLimit {
            // Stands in for the 5-hour meter when the plan has no 5-hour limit.
            return MeterView(title: "5 HOURS", value: "∞", amount: nil, fill: 1, color: DashboardStyle.unlimited,
                             caption: "UNLIMITED", stale: false, glow: DashboardStyle.unlimited)
        }
        return metric("5 HOURS", service: service, window: snapshot.fiveHour,
                      color: DashboardStyle.fiveHourBar(for: service), stale: stale, now: now)
    }

    /// The weekly meter. While the bar shows what is used, the per-model windows' part of
    /// it is drawn first in their own lighter tone, like Claude's settings do.
    private func sevenDayMetric(service: Service, snapshot: LimitSnapshot, stale: Bool, now: Date) -> MeterView {
        var meter = metric(snapshot.longWindowTitle, service: service, window: snapshot.sevenDay,
                           color: DashboardStyle.accent(for: service).opacity(0.72), stale: stale, now: now)
        if !service.showsRemaining {
            let share = snapshot.scoped.compactMap { $0.weeklySharePercent(at: now) }.reduce(0, +)
            if share > 0 {
                meter.highlight = (min(share / 100, meter.fill), DashboardStyle.weeklyShare(for: service))
            }
        }
        return meter
    }

    /// A per-model meter. With a share of the weekly limit, its bar takes that share's
    /// tone, and the share sits right of the bar: "12% OF WEEKLY · MAX 50%".
    private func scopedMetric(_ scoped: ScopedWindow, service: Service, soft: Color, stale: Bool, now: Date) -> MeterView {
        guard let used = scoped.weeklySharePercent(at: now) else {
            return metric(scoped.title, service: service, window: scoped.window, color: soft, stale: stale, now: now)
        }
        var meter = metric(scoped.title, service: service, window: scoped.window,
                           color: DashboardStyle.weeklyShare(for: service), stale: stale, now: now)
        meter.amount = Self.weeklyShareText(used: used, allowance: scoped.weeklyShare?.allowancePercent)
        return meter
    }

    static func weeklyShareText(used: Double, allowance: Double?) -> String {
        let usedText = String(format: "%.0f%% OF WEEKLY", used)
        guard let allowance else { return usedText }
        return usedText + String(format: " · MAX %.0f%%", allowance)
    }

    /// One window's meter. The number and bar show what `service` is displayed as (left
    /// or used). The number stays white; the bar's colour follows usage, so red still
    /// means "almost out". Stale numbers are dimmed so they don't read as current.
    private func metric(
        _ title: String, service: Service, window: LimitWindow?, color: Color, stale: Bool, now: Date
    ) -> MeterView {
        MeterView(
            title: "\(title) \(service.percentMeaning.uppercased())",
            value: window?.shownText(for: service, at: now) ?? "—",
            amount: nil,
            fill: (window?.shownPercent(for: service, at: now) ?? 0) / 100,
            color: DashboardStyle.pressureColor(window?.displayFraction(at: now) ?? 0, fallback: color),
            caption: window?.resetText(at: now)?.uppercased() ?? "NO WINDOW",
            stale: stale
        )
    }

    // MARK: - Balances

    private func creditMeter(_ meter: CreditMeter, service: Service, stale: Bool) -> MeterView {
        MeterView(
            title: meter.title,
            value: meter.value,
            amount: meter.amount,
            fill: meter.fill,
            color: DashboardStyle.pressureColor(meter.used, fallback: DashboardStyle.accent(for: service).opacity(0.72)),
            caption: meter.caption,
            stale: stale
        )
    }

    /// What a credit meter shows, worked out apart from the view so it can be tested.
    struct CreditMeter: Equatable {
        let title: String
        let value: String
        /// Dollars to the right of the bar, e.g. "$163 OF $250 LEFT".
        let amount: String?
        /// 0...1 of the bar that is filled.
        let fill: Double
        /// 0...1 spent, which picks the bar's colour.
        let used: Double
        let caption: String
    }

    /// Like Claude's own settings: the percentage and the bar show what is spent, the
    /// dollars what is left. A meter is hidden when the service did not report its value,
    /// and usage credits also while they are turned off.
    static func creditMeters(for service: Service, details: AccountDetails, now: Date) -> [CreditMeter] {
        guard service == .claude else { return [] }
        var meters: [CreditMeter] = []
        switch details.claudeUsageCredits {
        case .off, nil:
            break
        case .balance(let dollars):
            meters.append(CreditMeter(title: "USAGE CREDITS", value: usd(dollars), amount: "LEFT", fill: 0, used: 0, caption: "BALANCE"))
        case .spent(let dollars, let limit?) where limit > 0:
            let used = min(max(dollars / limit, 0), 1)
            meters.append(CreditMeter(
                title: "USAGE CREDITS", value: percent(used), amount: "\(dollarsText(max(limit - dollars, 0))) OF \(dollarsText(limit)) LEFT",
                fill: used, used: used, caption: "SPEND LIMIT"
            ))
        case .spent(let dollars, _):
            meters.append(CreditMeter(title: "USAGE CREDITS", value: usd(dollars), amount: "SPENT", fill: 0, used: 0, caption: "NO SPEND LIMIT"))
        }
        // Cloud credits are a grant that ends: once the date has passed they are gone.
        if let cloud = details.cloudCredits, cloud.expiresAt.map({ $0 > now }) ?? true {
            let caption = cloudExpiryText(cloud.expiresAt, spent: cloud.remaining < 0.005, now: now)
            if let limit = cloud.limit, limit > 0 {
                let used = 1 - min(max(cloud.remaining / limit, 0), 1)
                meters.append(CreditMeter(
                    title: "CLOUD CREDITS", value: percent(used), amount: "\(dollarsText(cloud.remaining)) OF \(dollarsText(limit)) LEFT",
                    fill: used, used: used, caption: caption
                ))
            } else {
                meters.append(CreditMeter(title: "CLOUD CREDITS", value: usd(cloud.remaining), amount: "LEFT", fill: 0, used: 0, caption: caption))
            }
        }
        return meters
    }

    /// Whole dollars, as Claude's settings show them, but cents below $10 so a small
    /// balance does not round to nothing.
    static func dollarsText(_ value: Double) -> String {
        value >= 10
            ? value.formatted(.currency(code: "USD").precision(.fractionLength(0)).locale(.english))
            : usd(value)
    }

    /// When the credits run out, or, with all of them spent, when the row goes away. A
    /// countdown within a week, without the minutes while it counts days, and further
    /// out the date: both stay within the meter's width.
    static func cloudExpiryText(_ date: Date?, spent: Bool, now: Date) -> String {
        guard let date else { return "NO EXPIRY DATE" }
        let verb = spent ? "DISAPPEARS" : "EXPIRES"
        let left = date.timeIntervalSince(now)
        if left <= 7 * 86400 {
            let words = LimitWindow.durationText(left).split(separator: " ")
            let shown = words.count > 4 ? words.dropLast(2) : words[...]
            return "\(verb) IN \(shown.joined(separator: " "))".uppercased()
        }
        let formatter = DateFormatter()
        formatter.locale = .english
        formatter.setLocalizedDateFormatFromTemplate("MMMd")
        return "\(verb) ON \(formatter.string(from: date).uppercased())"
    }

    private static func percent(_ fraction: Double) -> String {
        String(format: "%.0f%%", fraction * 100)
    }

    /// Tiles under the meters, two to a row on the meters' grid. A tile is hidden when
    /// the service did not report its value.
    @ViewBuilder
    private func detailTiles(_ rows: [DetailRow]) -> some View {
        if !rows.isEmpty {
            VStack(alignment: .leading, spacing: 9) {
                ForEach(Array(stride(from: 0, to: rows.count, by: 2)), id: \.self) { start in
                    HStack(alignment: .top, spacing: Self.meterSpacing) {
                        detailTile(rows[start])
                        if start + 1 < rows.count {
                            detailTile(rows[start + 1])
                        } else {
                            Color.clear.frame(height: 0)
                                .frame(minWidth: Self.meterWidth, maxWidth: .infinity)
                        }
                    }
                }
            }
        }
    }

    private func detailTile(_ row: DetailRow) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(row.label)
                .caption()
            Text(row.value)
                .font(.app(DashboardStyle.tileValueSize))
                .monospacedDigit()
                .foregroundStyle(.white.opacity(0.9))
                .lineLimit(1)
                .minimumScaleFactor(0.7)
        }
        .frame(minWidth: Self.meterWidth, maxWidth: .infinity, alignment: .leading)
    }

    struct DetailRow: Equatable {
        let label: String
        let value: String
    }

    static func detailRows(for service: Service, details: AccountDetails) -> [DetailRow] {
        var rows: [DetailRow] = []
        if let resets = details.limitResets {
            rows.append(DetailRow(label: "LIMIT RESETS", value: "\(resets)"))
        }
        switch service {
        case .codex:
            if details.codexCreditsUnlimited {
                rows.append(DetailRow(label: "CREDITS", value: "Unlimited"))
            } else if let credits = details.codexCredits {
                let dollars = credits / AccountDetails.codexCreditsPerDollar
                rows.append(DetailRow(
                    label: "CREDITS",
                    value: "\(credits.formatted(.number.precision(.fractionLength(0...2)).locale(.english))) credits · \(usd(dollars))"
                ))
            }
        case .claude:
            // Claude's credits are meters; see `creditMeters`.
            break
        default:
            // A balance has its own rows; see `balanceRows`.
            break
        }
        return rows
    }

    private func providerBalance(_ balance: Balance, totalCredits: Double?, service: Service,
                                 history: SpendHistory?, summary: SpendHistory.Summary?, stale: Bool) -> MeterView {
        let days = Self.providerRunway(balance: balance, history: history, summary: summary, service: service)
        let caption: String
        if let days {
            caption = days >= 365 ? "LASTS OVER A YEAR" : "LASTS ~\(Self.daysText(days)) AT THIS PACE"
        } else if totalCredits != nil {
            caption = "TOTAL CREDITS"
        } else {
            caption = ""
        }
        return MeterView(
            title: service == .qwenAPI ? "ALIBABA CLOUD BALANCE" : "BALANCE LEFT",
            value: SpendHistory.amount(balance.total, currency: balance.currency),
            amount: totalCredits.map { "OF \(SpendHistory.amount($0, currency: balance.currency))" },
            fill: totalCredits.map { balance.total / $0 } ?? 0,
            color: DashboardStyle.accent(for: service).opacity(0.72),
            caption: caption,
            stale: stale,
            showsBar: totalCredits != nil
        )
    }

    static func providerRunway(balance: Balance, history: SpendHistory?, summary: SpendHistory.Summary?, service: Service) -> Double? {
        guard service != .qwenAPI, balance.total > 0, history?.currency == balance.currency,
              summary?.weekComplete == true, let daily = summary?.dailyAverage, daily > 0 else { return nil }
        let days = balance.total / daily
        return days.isFinite ? days : nil
    }

    static func providerSpendRows(_ summary: SpendHistory.Summary, currency: String) -> [DetailRow] {
        var rows: [DetailRow] = []
        func add(_ title: String, _ amount: Double?) {
            if let amount { rows.append(DetailRow(label: title, value: SpendHistory.amount(amount, currency: currency))) }
        }
        if let today = summary.today { add("SPENT TODAY", today) }
        else { add("SPENT YESTERDAY", summary.yesterday) }
        add(summary.monthComplete ? "THIS MONTH" : "RECORDED THIS MONTH", summary.month)
        add(summary.weekComplete ? "PER DAY (7D)" : "PER REPORTED DAY", summary.dailyAverage)
        if let model = summary.topModel { rows.append(DetailRow(label: "TOP MODEL (7D)", value: model)) }
        return rows
    }

    /// The balance as a credit meter: the share of the last top-up that is left, the
    /// money beside the bar, and how long it lasts under it. The bar's colour follows
    /// the balance's level, so the user's threshold turns it red.
    static func balanceMeter(_ balance: Balance) -> CreditMeter {
        let fill = balance.fraction ?? 1
        let used: Double = switch balance.level {
        case .critical: 1
        case .warning: 0.75
        case .normal: min(1 - fill, 0.69)
        }
        let amount = balance.fullScale.map { "\(balance.format(balance.total)) OF \(balance.format($0)) LEFT" }
            ?? "\(balance.format(balance.total)) LEFT"
        return CreditMeter(
            title: "BALANCE LEFT",
            value: percent(fill),
            amount: amount,
            fill: fill,
            used: used,
            caption: balanceCaption(balance)
        )
    }

    /// Why the bar looks the way it does, most urgent first.
    static func balanceCaption(_ balance: Balance) -> String {
        if !balance.isAvailable { return "CALLS REJECTED · TOP UP" }
        if balance.isLow { return "BELOW YOUR ALERT" }
        if let days = balance.daysLeft {
            return days >= 365 ? "LASTS OVER A YEAR" : "LASTS ~\(daysText(days)) AT THIS PACE"
        }
        if balance.dailyBurn == 0 { return "NOTHING SPENT THIS WEEK" }
        return "OF THE LAST TOP-UP"
    }

    static func daysText(_ days: Double) -> String {
        if days < 1 {
            let hours = max(Int((days * 24).rounded()), 1)
            return hours == 1 ? "1 HOUR" : "\(hours) HOURS"
        }
        let whole = Int(days.rounded())
        return whole == 1 ? "1 DAY" : "\(whole) DAYS"
    }

    /// Tiles under the balance: spending by Limita's history, then what the balance is made of.
    static func balanceRows(_ balance: Balance) -> [DetailRow] {
        var rows: [DetailRow] = [
            DetailRow(label: "SPENT TODAY", value: balance.spentToday.map(balance.format) ?? "—"),
            DetailRow(label: "THIS MONTH", value: balance.spentThisMonth.map(balance.format) ?? "—"),
            DetailRow(label: "PER DAY", value: balance.dailyBurn.map { balance.format($0) } ?? "Collecting data"),
            DetailRow(label: "ALERT BELOW", value: balance.lowThreshold.map(balance.format) ?? "Off"),
        ]
        if balance.granted > 0 {
            rows.append(DetailRow(label: "TOPPED UP", value: balance.format(balance.toppedUp)))
            rows.append(DetailRow(label: "GRANTED", value: balance.format(balance.granted)))
        }
        rows += balance.others.map {
            DetailRow(label: "\($0.currency) BALANCE", value: Balance.format($0.total, currency: $0.currency))
        }
        return rows
    }

    private static func usd(_ value: Double) -> String {
        value.formatted(.currency(code: "USD").locale(.english))
    }
}

// MARK: - Pieces

/// A meter: the title on top, and under it the big value with the bar and the caption
/// after it, the value as tall as the two. Credits put their dollars right of the bar.
/// Stale numbers are dimmed so they don't read as current.
struct MeterView: View {
    let title: String
    let value: String
    var amount: String?
    /// 0...1 of the bar that is filled.
    let fill: Double
    let color: Color
    /// The first part of the fill, 0...`fill`, in its own colour: Fable's share of the
    /// weekly limit.
    var highlight: (fill: Double, color: Color)?
    let caption: String
    let stale: Bool
    var showsBar = true
    /// Tints the value and makes it and the bar shine in this colour.
    var glow: Color? = nil
    /// Shows a chevron after the title that folds the meter away.
    var onCollapse: (() -> Void)?

    func collapsible(_ action: @escaping () -> Void) -> MeterView {
        var meter = self
        meter.onCollapse = action
        return meter
    }

    /// Room for "100%", so the bars of all rows start at the same place.
    static let valueWidth: CGFloat = ExpandedView.textWidth(
        "100%", font: AppFont.ns(DashboardStyle.meterValueSize), tracking: 0
    )

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 4) {
                Text(title)
                    .caption(size: DashboardStyle.meterCaptionSize)
                    .lineLimit(1)
                if let onCollapse {
                    Button(action: onCollapse) {
                        Image(systemName: "chevron.down")
                            .font(.system(size: 7, weight: .bold))
                            .foregroundStyle(DashboardStyle.caption)
                            .frame(width: 14, height: 12)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(DashboardButtonStyle())
                    .accessibilityLabel("Hide \(title.lowercased())")
                }
            }

            HStack(alignment: .center, spacing: 10) {
                valueView
                    .frame(minWidth: Self.valueWidth, alignment: .leading)
                    .opacity(stale ? 0.55 : 1)

                VStack(alignment: .leading, spacing: 6) {
                    if showsBar {
                        HStack(spacing: 8) {
                            bar
                            if let amount {
                                Text(amount)
                                    .caption(size: DashboardStyle.meterCaptionSize)
                                    .monospacedDigit()
                                    .lineLimit(1)
                                    .fixedSize()
                                    .opacity(stale ? 0.55 : 1)
                            }
                        }
                    }
                    if !caption.isEmpty {
                        Text(caption)
                            .caption(size: DashboardStyle.meterCaptionSize)
                            .lineLimit(1)
                            .minimumScaleFactor(0.85)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// A shining meter has no number: its symbol, as wide as "100%". The font's own ∞
    /// is a narrow glyph, squeezed into a monospaced cell.
    @ViewBuilder
    private var valueView: some View {
        if let glow {
            Image(systemName: "infinity")
                .resizable()
                .fontWeight(.medium)
                .frame(width: Self.valueWidth, height: 30)
                // As tall as a percentage's line, so all rows keep their height.
                .padding(.vertical, 2)
                .foregroundStyle(glow)
                .shadow(color: glow, radius: 3)
                .shadow(color: glow, radius: 9)
                .accessibilityLabel(value)
        } else {
            Text(value)
                .font(.app(DashboardStyle.meterValueSize))
                .monospacedDigit()
                .lineLimit(1)
                .fixedSize()
        }
    }

    private var bar: some View {
        GeometryReader { geometry in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.white.opacity(0.09))
                Capsule()
                    .fill(color)
                    .frame(width: geometry.size.width * min(max(fill, 0), 1))
                    .opacity(stale ? 0.55 : 1)
                    .shadow(color: glow ?? .clear, radius: 5)
                if let highlight, highlight.fill > 0 {
                    Capsule()
                        .fill(highlight.color)
                        .frame(width: geometry.size.width * min(max(highlight.fill, 0), 1))
                        .opacity(stale ? 0.55 : 1)
                }
            }
        }
        .frame(height: 4)
    }
}

/// Folded meters, one capsule each like the activity toggle, left to right and onto the
/// next line when they run out of room. A tap unfolds the meter.
struct FoldedMeters: View {
    let names: [String]
    let unfold: (String) -> Void

    var body: some View {
        FlowLayout(spacing: 6) {
            ForEach(names, id: \.self) { name in
                Button { unfold(name) } label: {
                    HStack(spacing: 6) {
                        Text(name)
                            .font(.app(DashboardStyle.captionSize))
                            .tracking(DashboardStyle.captionTracking)
                            .lineLimit(1)
                        Image(systemName: "chevron.up")
                            .font(.system(size: 8, weight: .bold))
                    }
                    .foregroundStyle(DashboardStyle.caption)
                    .padding(.horizontal, 10)
                    .frame(height: 22)
                    .background(Capsule().fill(Color.white.opacity(0.08)))
                    .contentShape(Capsule())
                }
                .buttonStyle(DashboardButtonStyle())
                .accessibilityLabel("Show \(name.lowercased())")
            }
        }
    }
}

/// Lays its views out in rows, left to right, wrapping at the proposed width.
struct FlowLayout: Layout {
    var spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let frames = frames(for: subviews, width: proposal.width ?? .infinity)
        let width = frames.map(\.maxX).max() ?? 0
        let height = frames.map(\.maxY).max() ?? 0
        return CGSize(width: proposal.width.map { min($0, width) } ?? width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (subview, frame) in zip(subviews, frames(for: subviews, width: bounds.width)) {
            subview.place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY),
                          proposal: ProposedViewSize(frame.size))
        }
    }

    private func frames(for subviews: Subviews, width: CGFloat) -> [CGRect] {
        var frames: [CGRect] = []
        var x: CGFloat = 0
        var y: CGFloat = 0
        var rowHeight: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width {
                x = 0
                y += rowHeight + spacing
                rowHeight = 0
            }
            frames.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
        }
        return frames
    }
}

/// The app glyph on the menu-bar toggle shows the current state: plain while the icon is
/// shown, crossed out while it is hidden.
struct MenuBarIconGlyph: View {
    let crossedOut: Bool

    var body: some View {
        ZStack {
            Image("StatusIcon")
                .resizable()
                .renderingMode(.template)
                .frame(width: 13, height: 13)
            if crossedOut { GlyphSlash() }
        }
    }
}

/// The hover-pill toggle: a cursor, plain while the pill is on, crossed out while it is off.
struct HoverPillGlyph: View {
    let crossedOut: Bool

    var body: some View {
        ZStack {
            Image(systemName: "cursorarrow")
                .font(.system(size: 11, weight: .bold))
            if crossedOut { GlyphSlash() }
        }
    }
}

/// The floating-window toggle: a pin, plain while the dashboard floats, crossed out while
/// it hangs from the menu bar.
struct FloatingWindowGlyph: View {
    let crossedOut: Bool

    var body: some View {
        ZStack {
            Image(systemName: "pin.fill")
                .font(.system(size: 10, weight: .bold))
            if crossedOut { GlyphSlash() }
        }
    }
}

/// A slash over a header-button glyph. The dark rim cuts the glyph so the slash reads
/// at this size.
struct GlyphSlash: View {
    var body: some View {
        ZStack {
            Capsule()
                .fill(Color(white: 0.08))
                .frame(width: 4, height: 19)
                .rotationEffect(.degrees(-45))
            Capsule()
                .fill(Color.white)
                .frame(width: 1.6, height: 18)
                .rotationEffect(.degrees(-45))
        }
    }
}

/// Redraws when a countdown's minute changes and every 30 s for "UPDATED …", instead of
/// polling every second. `durationText` rounds up, so a countdown to `reset` changes at
/// `reset` minus whole minutes.
struct ResetTicks: TimelineSchedule {
    let resets: [Date]
    var interval: TimeInterval = 30

    func entries(from startDate: Date, mode: TimelineScheduleMode) -> AnySequence<Date> {
        AnySequence(sequence(first: startDate) { next(after: $0) })
    }

    func next(after date: Date) -> Date {
        var next = date.addingTimeInterval(interval)
        for reset in resets where reset > date {
            let minutes = (reset.timeIntervalSince(date) / 60).rounded(.down)
            var tick = reset.addingTimeInterval(-minutes * 60)
            if tick <= date { tick = tick.addingTimeInterval(60) }
            next = min(next, tick)
        }
        return next
    }
}

/// Traffic light for a service's headline window. Stale data keeps its colour, dimmed;
/// no data is grey.
struct LevelDot: View {
    let state: ServiceState
    let now: Date

    var body: some View {
        Circle()
            .fill(DashboardStyle.levelColor(state.level(at: now)))
            .opacity(state.isStale ? 0.4 : 1)
            .frame(width: 6, height: 6)
    }
}

struct ProviderLogo: View {
    let service: Service

    var body: some View {
        if let logo = service.logoName {
            Image(logo).resizable().interpolation(.high).scaledToFit()
        } else {
            Image(systemName: service.kind == .balance ? "creditcard" : "gauge.with.dots.needle.33percent")
                .resizable().scaledToFit()
        }
    }
}

struct ServiceBadge: View {
    let service: Service
    var size: CGFloat = 30

    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(DashboardStyle.accent(for: service).opacity(0.14))
            ProviderLogo(service: service)
                .frame(width: size * 0.5, height: size * 0.5)
        }
        .frame(width: size, height: size)
    }
}

/// Says that a service is in its peak hours, when work burns through its limits faster.
/// Sits in the header between the titles and the buttons.
struct PrimeTimeBadge: View {
    let notice: PrimeTimeNotice

    private static let iconSize: CGFloat = 26
    private static let spacing: CGFloat = 9
    private static let horizontalPadding: CGFloat = 14
    private static let verticalPadding: CGFloat = 7
    /// The app font has no bold face, so bold is the text drawn again this far to the right.
    private static let boldOffset: CGFloat = 0.5

    /// Room the badge takes, known before SwiftUI lays it out so the panel can be sized.
    /// A little slack covers SwiftUI's tracking, which measures wider than AppKit's.
    static func width(_ notice: PrimeTimeNotice) -> CGFloat {
        let font = AppFont.ns(DashboardStyle.captionSize)
        let text = max(
            ExpandedView.textWidth(notice.firstLine, font: font, tracking: DashboardStyle.captionTracking) + boldOffset,
            ExpandedView.textWidth(notice.detail, font: font, tracking: DashboardStyle.captionTracking)
        )
        return 2 * horizontalPadding + iconSize + spacing + text + 6
    }

    var body: some View {
        HStack(alignment: .center, spacing: Self.spacing) {
            BurningGauge()
                .frame(width: Self.iconSize, height: Self.iconSize)
            VStack(alignment: .leading, spacing: 2) {
                firstLine
                Text(notice.detail)
                    .foregroundStyle(.white.opacity(0.85))
            }
            .font(.app(DashboardStyle.captionSize))
            .tracking(DashboardStyle.captionTracking)
        }
        .padding(.horizontal, Self.horizontalPadding)
        .padding(.vertical, Self.verticalPadding)
        // Never wraps or truncates; `width` only reserves the room.
        .fixedSize()
        .background(Capsule().fill(DashboardStyle.primeTime.opacity(0.10)))
        .overlay(Capsule().stroke(DashboardStyle.primeTime.opacity(0.35), lineWidth: 1))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(notice.firstLine) \(notice.detail)")
    }

    /// The service name, when there is one, in bright bold: a second copy of the line,
    /// shifted right, with everything but the name transparent.
    @ViewBuilder
    private var firstLine: some View {
        let rest = Text(notice.title).foregroundColor(.white.opacity(0.85))
        if let strong = notice.strong {
            ZStack(alignment: .leading) {
                Text(strong).foregroundColor(.white) + rest
                (Text(strong).foregroundColor(.white) + Text(notice.title).foregroundColor(.clear))
                    .offset(x: Self.boldOffset)
            }
        } else {
            rest
        }
    }
}

/// The burning speedometer, looping through the frames of `PrimeTimeSprite`.
private struct BurningGauge: View {
    var body: some View {
        let frames = PrimeTimeSprite.frames
        TimelineView(.animation(minimumInterval: 1 / PrimeTimeSprite.fps)) { context in
            if frames.isEmpty {
                Color.clear
            } else {
                let index = Int(context.date.timeIntervalSinceReferenceDate * PrimeTimeSprite.fps) % frames.count
                Image(nsImage: frames[index])
                    .resizable()
                    .interpolation(.high)
            }
        }
    }
}

/// The badge animation: every frame in one sprite sheet, `prime-time.webp`, shared with
/// the Windows app. Built by `scripts/prime-time-sprite.sh` at the repo root; the numbers here must match it.
enum PrimeTimeSprite {
    static let fps: Double = 24
    static let columns = 14
    static let frameCount = 196
    static let framePixels = 78

    /// Cut once, on first use. Empty when the sheet is missing (e.g. `swift test`).
    @MainActor static let frames: [NSImage] = {
        guard let url = Bundle.main.url(forResource: "prime-time", withExtension: "webp"),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let sheet = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else { return [] }
        return cut(sheet)
    }()

    static func cut(_ sheet: CGImage) -> [NSImage] {
        cutFrames(sheet).map { NSImage(cgImage: $0, size: .zero) }
    }

    /// Each frame is drawn into a bitmap of its own. `CGImage.cropping` would keep
    /// the sheet lazily decoded by ImageIO, and every cropped frame would decode a full
    /// copy of it when drawn: hundreds of megabytes for a 26 pt badge.
    static func cutFrames(_ sheet: CGImage) -> [CGImage] {
        guard let colorSpace = CGColorSpace(name: CGColorSpace.sRGB) else { return [] }
        return (0..<frameCount).compactMap { index in
            guard let context = CGContext(
                data: nil,
                width: framePixels,
                height: framePixels,
                bitsPerComponent: 8,
                bytesPerRow: 0,
                space: colorSpace,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            ) else { return nil }
            // The sheet's rows count from the top, a context's y axis points up.
            let x = (index % columns) * framePixels
            let y = sheet.height - (index / columns + 1) * framePixels
            context.interpolationQuality = .none
            context.draw(sheet, in: CGRect(x: -x, y: -y, width: sheet.width, height: sheet.height))
            return context.makeImage()
        }
    }
}

/// Why the last live fetch failed, shown inline: tooltips never appear in a panel that
/// does not activate the app.
private struct ErrorLine: View {
    let text: String

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 5) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 9))
            Text(text)
                .font(.app(DashboardStyle.captionSize))
                .lineLimit(3)
                .fixedSize(horizontal: false, vertical: true)
        }
        .foregroundStyle(Color.yellow.opacity(0.9))
    }
}

/// The newest limit reset for a column, e.g. "RESET FOR EVERYONE · 5 HOURS AGO", with
/// the tracker's credit under it. Clicking the line opens the announcement; the credit
/// opens the tracker.
struct ResetLine: View {
    let event: ResetEvent
    let now: Date

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            title
            if let credit = event.source.credit, let site = event.source.site {
                Link(destination: site) {
                    Text(credit).caption(faint: true)
                }
                .buttonStyle(DashboardButtonStyle())
                .accessibilityLabel("Data from \(site.host ?? credit)")
            }
        }
    }

    @ViewBuilder
    private var title: some View {
        let text = HStack(alignment: .firstTextBaseline, spacing: 5) {
            Image(systemName: "arrow.counterclockwise")
                .font(.system(size: 8, weight: .bold))
                .foregroundStyle(DashboardStyle.accent(for: event.service))
            Text(event.title(at: now))
                .caption()
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
        }
        if let url = event.url {
            Link(destination: url) { text }
                .buttonStyle(DashboardButtonStyle())
        } else {
            text
        }
    }
}

private struct SetupMessage: View {
    let text: String
    let dismiss: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(text)
                .font(.app(DashboardStyle.valueSize))
                .foregroundStyle(.white.opacity(0.8))
                .lineLimit(6)
                .minimumScaleFactor(0.8)
                .fixedSize(horizontal: false, vertical: true)
            Button("OK", action: dismiss)
                .buttonStyle(DashboardButtonStyle())
                .font(.app(DashboardStyle.captionSize))
                .padding(.horizontal, 12)
                .frame(height: 22)
                .background(Capsule().fill(Color.white.opacity(0.12)))
        }
    }
}

/// Shown when no service is connected.
private struct ConnectPrompt: View {
    let store: LimitsStore

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Connect a service to see its limits.")
                .font(.app(DashboardStyle.valueSize))
                .foregroundStyle(.white.opacity(0.8))
            ForEach([Service.claude, .codex, .deepseek]) { service in
                Button {
                    // A key is needed first, and it is entered in Settings.
                    if service == .deepseek || service.usesProviderConnection {
                        store.onOpenSettings?(.providers)
                    } else {
                        store.connect(service)
                    }
                } label: {
                    DashboardRow(title: "Connect \(service.productName)", symbol: "plus") {
                        ServiceBadge(service: service, size: 26)
                    }
                }
                .buttonStyle(DashboardButtonStyle())
            }
            Button("More providers") { store.onOpenSettings?(.providers) }
                .buttonStyle(DashboardButtonStyle())
                .foregroundStyle(DashboardStyle.caption)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 14)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

// MARK: - Update

/// Shown in the header only while a newer Limita is out: an arrow down to a line,
/// in a neutral capsule. Installing swaps the app
/// and reopens it; a spinner stands in meanwhile.
///
/// The first time the dashboard shows a release, the button spells it out for a few
/// seconds: a capsule growing to the left over the empty header, the round button at
/// its right end. Either installs.
private struct UpdateButton: View {
    let updater: AppUpdater
    let release: AppUpdater.Release

    var body: some View {
        Button {
            updater.install()
        } label: {
            ZStack {
                Circle().fill(Color.white.opacity(0.14))
                Circle().strokeBorder(Color.white.opacity(0.35), lineWidth: 1)
                glyph
            }
            .frame(width: ExpandedView.headerButtonSize, height: ExpandedView.headerButtonSize)
        }
        .buttonStyle(DashboardButtonStyle())
        .disabled(updater.phase == .installing)
        .help(help)
        .accessibilityLabel("Install Limita \(release.version)")
        // Laid over the header so it neither moves the other buttons nor widens the panel.
        .overlay(alignment: .trailing) {
            if updater.isAnnouncing {
                announcement
                    .transition(.opacity.combined(with: .scale(scale: 0.6, anchor: .trailing)))
            }
        }
        .animation(.spring(duration: 0.35), value: updater.isAnnouncing)
        .onAppear { updater.announceIfNew(release) }
    }

    @ViewBuilder
    private var glyph: some View {
        if updater.phase == .installing {
            ProgressView().controlSize(.mini).tint(Color.white)
        } else {
            Image(systemName: "arrow.down.to.line")
                .font(.system(size: 10, weight: .bold))
                .foregroundStyle(Color.white)
        }
    }

    private var announcement: some View {
        Button {
            updater.install()
        } label: {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("LIMITA \(release.version) IS OUT")
                        .foregroundStyle(.white)
                    Text("CLICK TO UPDATE")
                        .foregroundStyle(.white.opacity(0.75))
                }
                .font(.app(DashboardStyle.captionSize))
                .tracking(DashboardStyle.captionTracking)
                .lineLimit(1)
                .fixedSize()
                ZStack {
                    Circle().fill(Color.white.opacity(0.18))
                    glyph
                }
                .frame(width: ExpandedView.headerButtonSize, height: ExpandedView.headerButtonSize)
            }
            .padding(.leading, 14)
            .padding(.trailing, 4)
            .padding(.vertical, 4)
            .background(Capsule().fill(DashboardStyle.raised))
            .overlay(Capsule().stroke(DashboardStyle.border, lineWidth: 1))
            .contentShape(Capsule())
        }
        .buttonStyle(DashboardButtonStyle())
        .fixedSize()
        // The capsule's round end sits where the button is.
        .padding(.trailing, -4)
        .accessibilityLabel("Install Limita \(release.version)")
    }

    private var help: String {
        switch updater.phase {
        case .installing: "Installing Limita \(release.version)…"
        case .failed(let reason): "Update failed: \(reason). Click to try again."
        case .idle: "Install Limita \(release.version)"
        }
    }
}

// MARK: - Style

enum DashboardStyle {
    static let healthy = Color(red: 0.32, green: 0.92, blue: 0.58)
    /// The prime-time badge's outline, matching the flames of its animation.
    static let primeTime = Color(red: 1, green: 0.45, blue: 0.18)
    static let raised = Color(red: 23.0 / 255, green: 26.0 / 255, blue: 30.0 / 255)
    static let border = Color(red: 41.0 / 255, green: 46.0 / 255, blue: 52.0 / 255)
    static let cornerRadius: CGFloat = 16

    /// Small uppercase labels on the dark dashboard.
    static let captionSize: CGFloat = 9.5
    static let caption = Color(red: 182.0 / 255, green: 187.0 / 255, blue: 194.0 / 255)
    /// The least important line, e.g. "UPDATED …".
    static let faintCaption = Color(red: 133.0 / 255, green: 141.0 / 255, blue: 150.0 / 255)
    static let captionTracking: CGFloat = 0.3
    /// The meters' titles and countdowns, a little larger than other captions.
    static let meterCaptionSize: CGFloat = 10.5
    /// The meters' percentages, as tall as the bar and countdown beside them.
    static let meterValueSize: CGFloat = 26
    /// Values next to captions, e.g. messages.
    static let valueSize: CGFloat = 11
    /// Values in the tiles under the meters, e.g. balances.
    static let tileValueSize: CGFloat = 13

    static func accent(for service: Service) -> Color {
        switch service {
        case .codex: Color(red: 0.31, green: 0.67, blue: 1)
        case .claude: Color(red: 1, green: 0.58, blue: 0.30)
        case .deepseek: Color(red: 91.0 / 255, green: 156.0 / 255, blue: 189.0 / 255)
        default: Color(red: 0.42, green: 0.53, blue: 1)
        }
    }

    /// Commits, apart from every service's colour.
    static let git = Color(red: 0.35, green: 0.83, blue: 0.55)

    /// The 5-hour meter of a plan without a 5-hour limit, on either service.
    static let unlimited = Color(red: 0.69, green: 0.42, blue: 1)

    /// Claude's two bars share the softer weekly tone; Codex keeps a brighter 5-hour bar.
    static func fiveHourBar(for service: Service) -> Color {
        service == .codex ? accent(for: service) : accent(for: service).opacity(0.72)
    }

    /// A model's share of the weekly limit, in the weekly bar and on the model's own
    /// meter: a lighter tone of the service's colour that stands out against the bar.
    static func weeklyShare(for service: Service) -> Color {
        switch service {
        case .codex: Color(red: 0.62, green: 0.82, blue: 1)
        case .claude: Color(red: 1, green: 0.78, blue: 0.58)
        default: Color(red: 0.68, green: 0.74, blue: 1)
        }
    }

    /// Orange from 70 %, red from 90 %.
    static func pressureColor(_ fraction: Double, fallback: Color) -> Color {
        if fraction >= 0.9 { return .red }
        if fraction >= 0.7 { return .orange }
        return fallback
    }

    static func levelColor(_ level: LimitLevel?) -> Color {
        switch level {
        case .normal: healthy
        case .warning: .yellow
        case .critical: .red
        case nil: .white.opacity(0.32)
        }
    }
}

/// The glyph, "LIMITA", its version and a line under them, at the left of a header.
struct AppTitle: View {
    let caption: String

    var body: some View {
        HStack(spacing: ExpandedView.headerSpacing) {
            ZStack {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(Color.white.opacity(0.10))
                Image("StatusIcon")
                    .resizable()
                    .renderingMode(.template)
                    .frame(width: 16, height: 16)
            }
            .frame(width: ExpandedView.appGlyphSize, height: ExpandedView.appGlyphSize)

            VStack(alignment: .leading, spacing: 1) {
                HStack(alignment: .firstTextBaseline, spacing: ExpandedView.versionGap) {
                    Text("LIMITA")
                        .font(.app(ExpandedView.appNameSize))
                        .tracking(ExpandedView.appNameTracking)
                    if !ExpandedView.versionText.isEmpty {
                        Text(ExpandedView.versionText)
                            .font(.app(ExpandedView.versionSize))
                            .tracking(DashboardStyle.captionTracking)
                            .foregroundStyle(DashboardStyle.faintCaption)
                    }
                }
                Text(caption)
                    .caption()
            }
        }
    }
}

/// A choice on the dark surface: icon, title and a symbol for what a click does.
struct DashboardRow<Icon: View>: View {
    let title: String
    let symbol: String
    var isHighlighted = false
    @ViewBuilder let icon: Icon

    var body: some View {
        HStack(spacing: 10) {
            icon
            Text(title)
                .font(.app(DashboardStyle.valueSize))
                .lineLimit(1)
            Spacer(minLength: 0)
            Image(systemName: symbol)
                .font(.system(size: 10, weight: .bold))
                .foregroundStyle(.white.opacity(0.6))
        }
        .padding(.horizontal, 10)
        .frame(height: 40)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(Color.white.opacity(isHighlighted ? 0.16 : 0.07))
        )
        .contentShape(Rectangle())
    }
}

extension View {
    /// The black, rounded surface of the dashboard and of windows that go with it.
    func dashboardSurface(isSnowing: Bool) -> some View {
        let shape = RoundedRectangle(cornerRadius: DashboardStyle.cornerRadius, style: .continuous)
        return background {
            shape.fill(Color.black)
            if isSnowing { Snowfall().clipShape(shape) }
        }
        .overlay { shape.stroke(Color.white.opacity(0.06), lineWidth: 1) }
    }
}

extension Text {
    /// The shared caption style for small labels.
    func caption(faint: Bool = false, size: CGFloat = DashboardStyle.captionSize) -> some View {
        font(.app(size))
            .tracking(DashboardStyle.captionTracking)
            .foregroundStyle(faint ? DashboardStyle.faintCaption : DashboardStyle.caption)
    }
}


private struct ProviderMotion {
    let id = UUID()
    let step: Int
    let target: Service
}

private struct ProviderSlide<Content: View>: View {
    let stride: CGFloat
    let motion: ProviderMotion?
    let onFinish: (ProviderMotion) -> Void
    @ViewBuilder let content: (CGFloat) -> Content

    @State private var progress: (id: UUID, position: CGFloat)?

    var body: some View {
        let position = motion.map { active in
            progress?.id == active.id ? progress?.position ?? 0 : (active.step == -1 ? 1 : 0)
        } ?? 0
        content(-stride * position)
            .background {
                if let motion {
                    ProviderAnimationClock { fraction in
                        let eased = 1 - pow(1 - fraction, 3)
                        progress = (motion.id, motion.step == 1 ? eased : 1 - eased)
                        if fraction >= 1 { onFinish(motion) }
                    }
                    .id(motion.id)
                }
            }
    }
}

/// Runs only while the track is moving and follows the window's display cadence.
private struct ProviderAnimationClock: NSViewRepresentable {
    let tick: (CGFloat) -> Void

    func makeNSView(context: Context) -> ClockView { ClockView() }

    func updateNSView(_ view: ClockView, context: Context) { view.tick = tick }

    static func dismantleNSView(_ view: ClockView, coordinator: ()) { view.stop() }

    final class ClockView: NSView {
        var tick: ((CGFloat) -> Void)?
        private var link: CADisplayLink?
        private var start: CFTimeInterval?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stop()
            guard window != nil else { return }
            let link = displayLink(target: self, selector: #selector(frame(_:)))
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
            link.add(to: .main, forMode: .common)
            self.link = link
        }

        func stop() {
            link?.invalidate()
            link = nil
            start = nil
        }

        @objc private func frame(_ link: CADisplayLink) {
            let time = link.targetTimestamp
            let start = self.start ?? link.timestamp
            self.start = start
            let fraction = min(1, max(0, (time - start) / 0.22))
            tick?(fraction)
            if fraction >= 1 { stop() }
        }
    }
}
