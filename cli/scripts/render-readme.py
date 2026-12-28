"""Rebuild the localized README SVGs with Python 3.9+ (standard library).

Run python3 scripts/render-readme.py from the repository root. This is a
deterministic illustration of the terminal UI. It never runs Git or the app,
reads a user profile or inspects a terminal. The fixtures below are fictional.
"""

from datetime import date, timedelta
from html import escape
from itertools import groupby
from math import ceil, sqrt
from pathlib import Path
from random import Random


OUT = Path(__file__).resolve().parents[1] / "docs" / "assets"
CELL_WIDTH_PX, CELL_HEIGHT_PX = 12, 24
TEXT_BASELINE_PX = 19
TOUR_DURATION_SECONDS = 12
FADE_FRACTION = 0.01
KEYPRESS_FRACTION = 0.032

BG, FG, GREEN, RED = "#171a28", "#d9e2ff", "#9ece6a", "#f7768e"

# Accent, highlight, muted, frame and heatmap colors from src/ui/palette.rs.
PALETTES = {
    "Ocean":  "7aa2f7 e0af68 9aa5ce 414868 347787 3191a3 2badc1 2ac3de",
    "Mint":   "5ddbb2 f4c987 92b7b0 355d59 397666 529c77 75c991 a6e3a1",
    "Amber":  "e9b872 8bcdce c2a891 69513c 905340 b15b3d c96b44 e68a58",
    "Violet": "bb9af7 73daca b1a2c6 5b476f 775589 9969a6 c08ac3 e0afdc",
}


def colors(name):
    return ["#" + value for value in PALETTES[name].split()]


def number(n):
    return f"{n:,}".replace(",", " ")


def daily_activity(selected):
    rng = Random(23)
    activity_by_weekday = [0.83, 0.9, 0.94, 0.91, 0.81, 0.31, 0.22]
    year_start = date(2025, 1, 1)

    days = {}
    for offset in range(365):
        day = year_start + timedelta(days=offset)
        active = rng.random() < activity_by_weekday[day.weekday()]
        count = 1 + int(17 * rng.random() ** 2.3) if active else 0

        holiday = offset < 5 or 182 <= offset < 192
        if holiday:
            count = 0
        if 249 <= offset <= 267:
            count = max(3, count)
        days[day] = count

    # Keep the sample commits in the project preview consistent with the heat map.
    preview_dates = [
        date(2025, 1, 8),
        date(2025, 12, 18),
        date(2025, 12, 19),
        date(2025, 12, 22),
        date(2025, 12, 29),
    ]
    for day in preview_dates:
        days[day] = max(2, days[day])

    days[date(2025, 9, 11)] = 21
    days[selected] = 6

    return days


def distribute(weights, total):
    scale = total / sum(weights)
    values = [round(scale * weight) for weight in weights]

    # Keep the sum exact after rounding individual bins.
    values[-1] += total - sum(values)
    return values


def longest_streak(counts):
    streaks = groupby(counts, bool)
    return max(sum(1 for _ in days) for active, days in streaks if active)


SELECTED = date(2025, 11, 18)
DAYS = daily_activity(SELECTED)
TOTAL = sum(DAYS.values())
ACTIVE = sum(bool(n) for n in DAYS.values())
STREAK = longest_streak(DAYS.values())
PEAK = max(DAYS, key=DAYS.get)
WEEK = [sum(n for d, n in DAYS.items() if d.weekday() == i) for i in range(7)]

HOUR_WEIGHTS = [
    8, 4, 2, 0, 0, 0, 3, 5, 13, 35, 40, 55,
    39, 27, 43, 61, 58, 51, 35, 14, 17, 26, 21, 14,
]
HOURS = distribute(HOUR_WEIGHTS, TOTAL)

PROJECT_NAMES = [
    "orbit", "spectrum", "nightly", "atlas-web", "bloom", "waypoint",
    "station", "skyline", "octave", "arc", "lab-notes", "ledger",
]
PROJECT_WEIGHTS = [220, 173, 125, 92, 75, 58, 45, 37, 26, 18, 12, 8]
PROJECTS = list(zip(PROJECT_NAMES, distribute(PROJECT_WEIGHTS, TOTAL)))
TOP_COUNT = PROJECTS[0][1]

PREVIOUS_TOTAL = 1_240
ADDED, REMOVED = 47_828, 13_276
OID = "ca7d1409b4a1f560e1a1369de7ba2435a0f498c1"
EMAIL = "dev@example.invalid"


class Terminal:
    """Render a terminal cell grid as portable, selectable SVG text."""

    def __init__(self, locale, title, palette="Ocean", cols=100, rows=26):
        self.locale = locale
        self.cols, self.rows = cols, rows
        self.footer_row = rows - 1
        self.tab_row = 2 if rows >= 30 else 1
        self.footer_keys = {}
        self.accent, self.hot, self.muted, self.border, *self.heat = colors(palette)

        w = cols * CELL_WIDTH_PX + 48
        h = rows * CELL_HEIGHT_PX + 88
        self.svg = [f'''<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-labelledby="title" xml:lang="{locale}">
<title id="title">lcommit-recap · {escape(self.t(*title))}</title>
<desc>{self.t("Иллюстрация на вымышленных данных.", "Illustration with fictional data.")}</desc>
<style>
text {{font-family:Menlo,"DejaVu Sans Mono","Liberation Mono",monospace;font-size:20px;white-space:pre;font-variant-ligatures:none}}
@media (prefers-reduced-motion: reduce) {{.motion {{display:none}}}}
</style>
<rect x="1" y="1" width="{w-2}" height="{h-2}" rx="21" fill="{BG}" stroke="#414868" stroke-width="2"/>
<path d="M2 50V22Q2 2 22 2H{w-22}Q{w-2} 2 {w-2} 22V50Z" fill="#24283b"/>
<path d="M2 50H{w-2}" stroke="#373d56"/>
<circle cx="29" cy="26" r="8" fill="#ff605c"/>
<circle cx="56" cy="26" r="8" fill="#ffbd44"/>
<circle cx="83" cy="26" r="8" fill="#00ca4e"/>
<text x="{w//2}" y="32" fill="#afb9d6" text-anchor="middle" style="font-size:17px">lcommit-recap</text>
<g transform="translate(24 68)" xml:space="preserve">''']

    def t(self, ru, en):
        return ru if self.locale == "ru" else en

    def save(self, name):
        dest = OUT / f"{name}-{self.locale}.svg"
        document = "\n".join(self.svg) + "\n</g>\n</svg>\n"
        if dest.exists() and dest.read_text(encoding="utf-8") == document:
            return

        dest.write_text(document, encoding="utf-8")

    def text(self, x, y, value, color=FG, bold=False):
        value = str(value)
        if not value:
            return x
        if x < 0 or y < 0 or x + len(value) > self.cols or y >= self.rows:
            raise ValueError(f"{self.locale} ({x}, {y}) overflows: {value!r}")

        left = x * CELL_WIDTH_PX
        baseline = y * CELL_HEIGHT_PX + TEXT_BASELINE_PX
        width = len(value) * CELL_WIDTH_PX
        weight = ' font-weight="bold"' if bold else ""

        self.svg.append(
            f'<text x="{left:g}" y="{baseline:g}" fill="{color}"{weight} '
            f'textLength="{width}" lengthAdjust="spacingAndGlyphs">{escape(value)}</text>'
        )
        return x + len(value)

    def right(self, x, y, value, color=FG, bold=False):
        self.text(x - len(value), y, value, color, bold=bold)

    def center(self, y, value, color=FG, bold=False):
        self.text((self.cols - len(value)) / 2, y, value, color, bold=bold)

    def rect(self, x, y, w, h, color=BG, opacity=1):
        left, top = x * CELL_WIDTH_PX, y * CELL_HEIGHT_PX
        width, height = w * CELL_WIDTH_PX, h * CELL_HEIGHT_PX
        self.svg.append(
            f'<rect x="{left:g}" y="{top:g}" width="{width:g}" height="{height:g}" '
            f'fill="{color}" opacity="{opacity}"/>'
        )

    def panel(self, x, y, w, h, title, right="", focus=False):
        stroke = self.accent if focus else self.border
        left = CELL_WIDTH_PX * x + CELL_WIDTH_PX // 2
        top = CELL_HEIGHT_PX * y + CELL_HEIGHT_PX // 2
        width = CELL_WIDTH_PX * (w - 1)
        height = CELL_HEIGHT_PX * (h - 1)
        self.svg.append(
            f'<rect x="{left}" y="{top}" width="{width}" height="{height}" '
            f'rx="11" fill="none" stroke="{stroke}" stroke-width="2"/>'
        )

        label = "◆ " + title if focus else title
        self.badge(x + 1, y, label, self.accent if focus else FG, bold=focus)
        if right:
            self.badge(x + w - 3 - len(right), y, right, self.muted)

    def badge(self, x, y, text, color, bold=False):
        self.rect(x, y, len(text) + 2, 1)
        self.text(x + 1, y, text, color, bold=bold)

    def hotkeys(self, row, labels, x=1, end=None):
        end = end or self.cols - 1
        gap = 3 if self.cols >= 102 else 2
        for key, label in labels:
            key = "[ ]" if key == "[ ]" else f"[{key}]"
            if x + len(key) + 1 + len(label) > end:
                continue

            if row == self.footer_row:
                self.footer_keys[key] = x
            x = self.text(x, row, key, self.accent, bold=True)
            x = self.text(x + 1, row, label, self.muted) + gap

    def overlay(self, stage, start, end):
        # Without SMIL the opaque calendar is the entire first frame.
        visible_from = start + FADE_FRACTION
        visible_until = end - FADE_FRACTION
        times = f"0;{start:g};{visible_from:.3f};{visible_until:.3f};{end:g};1"

        self.svg.append(f'<g class="motion" data-stage="{stage}" opacity="0">')
        self.svg.append(
            f'<animate attributeName="opacity" values="0;0;1;1;0;0" '
            f'keyTimes="{times}" dur="{TOUR_DURATION_SECONDS}s" repeatCount="indefinite"/>'
        )

    def press(self, key, start):
        x = self.footer_keys[key]
        self.overlay("key", start, start + KEYPRESS_FRACTION)
        self.rect(x, self.footer_row, len(key), 1, self.hot)
        self.text(x, self.footer_row, key, BG, bold=True)
        self.svg.append("</g>")

    def header(self, tab=0, menu=False, update=False):
        t = self.t
        w = self.cols
        self.text(2, 0, "●─╮ lcommit-recap", FG, bold=True)
        self.status = t("Локально   SQLCipher  RU", "Local   SQLCipher  EN")
        self.right(w - 2, 0, self.status, self.muted)

        first_key = 21
        if update:
            badge = "[U] ↑ 0.4.1"
            self.rect(20, 0, len(badge), 1, self.accent)
            self.text(20, 0, badge, BG, bold=True)
            first_key += len(badge) + 1
        if not menu:
            shortcuts = [
                ("Space", t("Истории", "Stories")),
                ("S", t("Настройки", "Settings")),
                ("R", t("Сканировать", "Rescan")),
                ("U", t("Обновления", "Updates")),
                ("I", t("Источники", "Sources")),
            ]
            self.hotkeys(0, shortcuts, first_key, w - 3 - len(self.status))

        self.tabs(tab)
        self.filters()

    def tabs(self, selected):
        y = self.tab_row
        x = 2
        tabs = self.t(
            ["Итоги", "Проекты", "Аналитика", "На этом устройстве"],
            ["Recap", "Projects", "Analysis", "On this device"],
        )
        for i, label in enumerate(tabs):
            active = i == selected
            shade = self.accent if active else self.muted
            end = self.text(x, y, f"[{i+1}] {label}", shade, bold=active)
            if active:
                self.rect(x, y + 0.93, end - x, 0.06, self.accent)
            x = end + 7

    def filters(self):
        row = 2 * self.tab_row
        filters = [
            (2, "P", "‹ 2025 ›"),
            (self.cols // 4 + 1, "F", self.t("Все репозитории", "All repositories")),
            (self.cols * 5 // 8, "A", self.t("Мои профили", "My profiles")),
        ]
        for x, key, value in filters:
            self.text(x, row, f"[{key}]", self.accent, bold=True)
            self.text(x + 4, row, value)

    def footer(self, action, move="↑↓", label=None, calendar=False):
        t = self.t
        keys = [("Tab", t("Блок", "Panel")), ("Enter", action), (move, label or t("Выбор", "Select"))]
        if calendar:
            keys.append(("←→", t("Неделя", "Week")))
        keys.extend([("?", t("Помощь", "Help")), ("Q", t("Выход", "Quit")), ("C", t("Коммиты", "Commits"))])
        self.hotkeys(self.footer_row, keys)

    def modal(self, y, width, height, title, pos, margin=1):
        self.rect(0, 1, self.cols, self.rows - 2, BG, opacity=0.73)

        x = (self.cols - width) // 2
        self.rect(x - margin, y - margin, width + 2 * margin, height + 2 * margin)
        self.panel(x, y, width, height, title, pos, focus=True)
        self.rect(0, self.footer_row, self.cols, 1)

        return x + 2

    def item(self, x, y, label, chosen=False):
        if chosen:
            self.rect(x, y, self.cols - 2 * x, 1, self.accent)
            self.text(x, y, "›", BG, bold=True)

        self.text(x + 2, y, label, BG if chosen else FG, bold=chosen)


def weekday_totals(screen, top, wide):
    t = screen.t
    weekdays = t("Пн Вт Ср Чт Пт Сб Вс", "Mon Tue Wed Thu Fri Sat Sun").split()
    total_x = screen.cols - (7 if wide else 15)
    title = t("Всего", "Total") if wide else t("За период", "In period")
    screen.text(total_x, top, title, screen.muted)

    largest = max(WEEK)
    for i, label in enumerate(weekdays):
        y = top + i + 1
        shade = screen.hot if SELECTED.weekday() == i else screen.muted
        screen.text(2, y, label, shade)
        screen.right(screen.cols - 2, y, number(WEEK[i]))
        if not wide:
            screen.rect(total_x, y + 0.1, 8 * WEEK[i] / largest, 0.8, screen.muted)


def heat_cell(cells, day, x, y, step):
    level = ceil(4 * sqrt(DAYS[day] / DAYS[PEAK]))
    if level == 0:
        for col in range(x, x + step):
            left = col * CELL_WIDTH_PX + 4
            top = y * CELL_HEIGHT_PX + 10
            cells[0].append(f"M{left} {top}h4v4h-4Z")
        return

    left = x * CELL_WIDTH_PX + 1
    top = y * CELL_HEIGHT_PX + 1
    width = step * CELL_WIDTH_PX - 2
    height = CELL_HEIGHT_PX - 2
    cells[level].append(f"M{left} {top}h{width}v{height}h-{width}Z")


def calendar_grid(screen, top):
    wide = screen.cols == 120
    step = 2 if wide else 1
    months = screen.t(
        "Янв Фев Мар Апр Май Июн Июл Авг Сен Окт Ноя Дек",
        "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec",
    ).split()
    weekday_totals(screen, top, wide)

    # One path per heat level keeps the year compact, even in a static viewer.
    cells = [[] for _ in range(5)]
    monday = date(2024, 12, 30)
    month = 0
    x = 6
    for week in range(53):
        start = monday + timedelta(weeks=week)
        end = min(start + timedelta(days=6), date(2025, 12, 31))
        if end.month != month:
            if month and not wide:
                x += 1
            month = end.month
            screen.text(x, top, months[month - 1], screen.muted)

        for i in range(7):
            day = start + timedelta(days=i)
            if day not in DAYS:
                continue

            y = top + i + 1
            if day == SELECTED:
                screen.rect(x, y, step, 1, screen.hot)
                screen.text(x, y, "◆" * step, BG, bold=True)
                continue

            heat_cell(cells, day, x, y, step)
        x += step

    for level, shade in enumerate([screen.border] + screen.heat):
        opacity = [1, 0.52, 0.73, 0.88, 1][level]
        path = "".join(cells[level])
        screen.svg.append(f'<path fill="{shade}" opacity="{opacity}" d="{path}"/>')


def annual_summary(screen, start):
    t = screen.t
    growth = 100 * (TOTAL - PREVIOUS_TOTAL) / PREVIOUS_TOTAL
    comparison = f"{growth:+.1f}% " + t("к прошлому году", "vs last year")
    screen.panel(0, start, screen.cols, 4, t("Итоги года", "Year in review"), comparison)

    metrics = [
        (t("Коммиты", "Commits"), TOTAL),
        (t("Активных дней", "Active days"), ACTIVE),
        (t("Проекты", "Projects"), len(PROJECTS)),
        (t("Слияния", "Merges"), 82),
    ]
    col = (screen.cols - 4) // len(metrics)
    for i, (label, count) in enumerate(metrics):
        screen.text(2 + i * col, start + 1, f"{label}  {number(count)}", FG, bold=True)

    lines = t("строк", "lines")
    screen.text(2, start + 2, f"+{number(ADDED)} {lines}", GREEN)
    screen.text(2 + col, start + 2, f"−{number(REMOVED)} {lines}", RED)
    average = t("В активный день", "Per active day")
    screen.text(2 + 2 * col, start + 2, f"{average}  {TOTAL / ACTIVE:.1f}", screen.muted)
    if screen.cols >= 108:
        screen.text(2 + 3 * col, start + 2, t("[C] Все коммиты", "[C] All commits"), screen.accent)


def highlights(screen, top):
    t = screen.t
    half = screen.cols // 2
    screen.panel(0, top, half, 6, t("Главные проекты", "Top projects"), t("[2] Все", "[2] All"))
    screen.panel(half + 1, top, half - 1, 6, t("Рекорды", "Highlights"))

    show_share = screen.cols >= 108
    bar_x = 4 + (half - 4) * 2 // 5
    bar_width = half - bar_x - (17 if show_share else 8)
    peak_hour = HOURS.index(max(HOURS))
    records = [
        (t("Серия дней", "Day streak"), str(STREAK)),
        (t("Лучший день", "Peak day"), f"{PEAK:%d.%m}   {DAYS[PEAK]}"),
        (t("Пиковый час", "Peak hour"), f"{peak_hour:02}:00   {max(HOURS)}"),
        (t("Макс. коммит", "Largest commit"), t("1 482 стр.", "1 482 lines")),
    ]
    for i, (name, value) in enumerate(records):
        y = top + 1 + i
        project, count = PROJECTS[i]
        total = f"{count}    {100 * count / TOTAL:.1f}%" if show_share else str(count)
        screen.text(4, y, project)
        screen.rect(bar_x, y + 0.06, bar_width * count / TOP_COUNT, 0.88, screen.heat[-1])
        screen.right(half - 2, y, total)
        screen.text(half + 5, y, name)
        screen.right(screen.cols - 2, y, value)


def dashboard(screen, dialog=False, update=False):
    t = screen.t
    start = 2 * screen.tab_row + 1
    gap = 1 if screen.rows >= 30 else 0
    calendar_top = start + 4 + gap
    calendar_bottom = calendar_top + 11

    screen.header(menu=dialog, update=update)
    annual_summary(screen, start)

    legend = t("Меньше ·░▒▓█ Больше", "Less ·░▒▓█ More")
    screen.panel(0, calendar_top, screen.cols, 12, t("Активность", "Activity"), legend, focus=True)
    calendar_grid(screen, calendar_top + 2)

    label = t("Коммиты", "Commits")
    prompt = t("[Tab] К проектам", "[Tab] To projects")
    screen.badge(2, calendar_bottom, f"{SELECTED}   {label} {DAYS[SELECTED]}", screen.hot)
    screen.badge(screen.cols - 4 - len(prompt), calendar_bottom, prompt, screen.muted)

    highlights(screen, calendar_bottom + 1 + gap)
    screen.footer(t("Коммиты дня", "Day commits"), label=t("День", "Day"), calendar=True)


def commits(screen):
    t = screen.t
    entries = [
        ("18:42", OID[:9], "orbit"),
        ("17:51", "921b5ea3d", "orbit"),
        ("15:31", "36f0cb28a", "spectrum"),
        ("14:09", "97a169602", "nightly"),
        ("11:08", "ae2596f44", "spectrum"),
        ("09:37", "9ea68f854", "orbit"),
    ]

    x = screen.modal(10, 110, 10, f"{SELECTED} · {len(entries)}", f"1 / {len(entries)}")
    for i, (stamp, oid, repo) in enumerate(entries):
        label = f"{SELECTED} {stamp}  {oid}  {repo}  {EMAIL}"
        screen.item(x, 12 + i, label, chosen=i == 0)

    hints = [
        ("Enter", t("Выбрать", "Select")),
        ("D", "Diff"),
        ("Esc", t("Назад", "Back")),
        ("/", t("Поиск", "Search")),
        ("↑↓", t("Выбор", "Select")),
    ]
    screen.hotkeys(screen.footer_row, hints)


def commit(screen):
    t = screen.t
    x = screen.modal(9, 110, 11, f"orbit · {OID[:9]}", "1 / 5")
    hint = t("[D] Весь diff   [Enter] На файле — его diff", "[D] Full diff   [Enter] File diff")
    screen.text(x, 11, hint, screen.muted)

    details = [
        t("Пропускать повторы дат при подсчёте серии", "Skip duplicate dates when counting a streak"),
        f"{SELECTED} 18:42:15  {EMAIL}",
        OID,
        "~/Projects/orbit",
        "       +8 −5  src/streak.rs",
    ]
    for i, label in enumerate(details):
        screen.item(x, 13 + i, label, chosen=i == 0)

    hints = [
        ("D", t("Весь diff", "Full diff")),
        ("Enter", t("Файл", "File")),
        ("Esc", t("Назад", "Back")),
        ("/", t("Поиск", "Search")),
        ("↑↓", t("Выбор", "Select")),
    ]
    screen.hotkeys(screen.footer_row, hints)


def diff_header(screen):
    t = screen.t
    screen.rect(0, 0, screen.cols, screen.rows)
    screen.text(1, 0, "orbit", FG, bold=True)
    screen.text(8, 0, OID[:10], screen.accent)
    screen.right(screen.cols - 1, 0, t("Готово", "Loaded"), GREEN, bold=True)
    screen.text(1, 1, t("Файл 1/1", "File 1/1"), screen.muted)
    screen.text(11, 1, "src/streak.rs", FG, bold=True)

    title = t("Сравнение · авто", "Split · auto")
    screen.panel(0, 2, screen.cols, screen.rows - 3, title, "1 / 25", focus=True)
    screen.text(27, 3, t("Было", "Before"), RED, bold=True)
    screen.text(87, 3, t("Стало", "After"), GREEN, bold=True)
    screen.text(1, 4, "▸", screen.hot)
    screen.text(2, 4, "diff --git a/src/streak.rs b/src/streak.rs", screen.accent, bold=True)

    metadata = ["index 9f2ccbf..ead7124 100644", "--- a/src/streak.rs", "+++ b/src/streak.rs"]
    for y, meta in enumerate(metadata, 5):
        screen.text(2, y, meta, screen.muted)
    hunk = "@@ -18,11 +18,13 @@ fn longest(days: &[i32]) -> usize {"
    screen.text(2, 8, hunk, screen.heat[-1], bold=True)


def diff(screen):
    t = screen.t
    diff_header(screen)
    before, after = 2, 62

    def side(x, start_line, row, lines, sign=" "):
        color = {" ": FG, "+": GREEN, "-": RED}[sign]
        for i, content in enumerate(lines):
            screen.text(x, row + i, str(start_line + i), screen.muted)
            screen.text(x + 3, row + i, sign + content, color)

    # The second hunk adds another line beyond the two in the first hunk.
    for x, offset, final_line in [(before, 0, 45), (after, 2, 48)]:
        side(x, 18, 9, [
            "    let mut current = 0;",
            "    let mut previous = None;",
            "    for &day in days {",
        ])
        side(x, 26 + offset, 19, [
            "        longest = longest.max(current);",
            "        previous = Some(day);",
            "    }",
        ])
        side(x, 42 + offset, 23, [
            "    #[test]",
            "    fn consecutive_days() {",
            "        assert_eq!(longest(&[1, 2]), 2);",
        ])
        side(x, final_line, 27, ["    }"])

    side(before, 21, 12, [
        "        if previous == Some(day - 1) {",
        "            current += 1;",
        "        } else {",
        "            current = 1;",
        "        }",
    ], sign="-")
    side(after, 21, 12, [
        "        if previous == Some(day) {",
        "            continue;",
        "        }",
        "        current = match previous {",
        "            Some(p) if p + 1 == day => current + 1,",
        "            _ => 1,",
        "        };",
    ], sign="+")

    screen.text(2, 22, "@@ -42,5 +44,6 @@ mod tests {", screen.heat[-1], bold=True)
    side(after, 47, 26, ["        assert_eq!(longest(&[1, 2, 2, 3]), 3);"], sign="+")

    for start, height in [(3, 1), (9, 13), (23, 5)]:
        screen.rect(59.45, start, 0.12, height, screen.border)
    screen.rect(119.4, 4, 0.2, 23, screen.accent)

    hints = [
        ("Esc", t("Назад", "Back")),
        ("V", t("Вид", "View")),
        ("/", t("Поиск", "Search")),
        ("[ ]", t("Файл", "File")),
        ("↑↓", t("Строки", "Lines")),
        ("←→", t("Сдвиг", "Scroll")),
        ("PgUp/PgDn", t("Страница", "Page")),
    ]
    screen.hotkeys(screen.footer_row, hints)


def tour(locale):
    title = ("От календаря к изменениям в коде", "From calendar to code changes")
    screen = Terminal(locale, title, cols=120, rows=30)
    dashboard(screen)
    screen.press("[Enter]", 0.21)

    # Overlap the fades so the dashboard never flashes between two dialogs.
    stages = [
        (commits, "[Enter]", 0.24, 0.44),
        (commit, "[D]", 0.42, 0.65),
        (diff, None, 0.63, 0.99),
    ]
    for paint, key, start, end in stages:
        screen.overlay(paint.__name__, start, end)
        if paint != diff:
            screen.rect(21, 0, screen.cols - 23 - len(screen.status), 1)

        paint(screen)
        if key:
            screen.press(key, end - 0.05)
        screen.svg.append("</g>")

    screen.save("tour")


def projects(locale):
    s = Terminal(locale, ("Проекты", "Projects"))
    t = s.t
    s.header(tab=1)

    title = t("Проекты по коммитам", "Projects by commits")
    s.panel(0, 3, 60, 22, title, f"1/{len(PROJECTS)}", focus=True)
    s.text(4, 4, t("№   Репозиторий", "#   Repository"), s.muted)
    s.text(42, 4, t("Коммиты    Доля", "Commits   Share"), s.muted)

    for i, (name, count) in enumerate(PROJECTS):
        y = 5 + i
        selected = i == 0
        marker = "›" if selected else " "
        label = f"{marker} {i+1:>2}  {name} "
        totals = f"{count:>7}   {100 * count / TOTAL:>5.1f}%"
        if selected:
            s.rect(2, y, len(label), 1, s.accent)

        s.text(2, y, label, BG if selected else FG, bold=selected)
        s.rect(23, y + 0.07, 18 * count / TOP_COUNT, 0.86, GREEN)
        s.text(42, y, totals, s.accent if selected else FG)

    project_preview(s)
    s.footer(t("Открыть проект", "Open project"))
    s.save("projects")


def project_preview(s):
    t = s.t

    s.panel(61, 3, 39, 22, t("Выбранный проект", "Selected project"), "[Enter]")
    s.text(63, 4, "orbit", s.accent, bold=True)
    s.text(63, 5, "~/Projects/orbit", s.muted)
    s.text(63, 7, "2025-01-08 — 2025-12-29")
    s.text(63, 8, t("Коммиты", "Commits"))
    s.right(98, 8, str(TOP_COUNT), GREEN)
    s.text(63, 9, t("Доля", "Share"))
    s.right(98, 9, f"{100 * TOP_COUNT / TOTAL:.1f}%", GREEN)

    s.text(63, 11, t("Частые файлы", "Frequent files"), s.accent)
    files = [("src/lib.rs", 92), ("src/streak.rs", 76), ("src/main.rs", 64), ("README.md", 37)]
    for row, (name, count) in enumerate(files, 12):
        s.text(63, row, name)
        s.right(98, row, f"{count} ×", GREEN)

    s.text(63, 17, t("Последние коммиты · строки", "Recent commits · lines"), s.accent)
    recent = [
        ("29 16:42", "518cbac3", 26),
        ("29 15:18", "6e1947b3", 64),
        ("22 18:41", "2f930e4c", 116),
        ("19 09:14", "c654ad8d", 5),
        ("18 19:23", "041f49c5", 63),
        ("18 11:38", "212519c0", 27),
    ]
    for row, (stamp, oid, size) in enumerate(recent, 18):
        s.text(63, row, f"2025-12-{stamp}  {oid}")
        s.right(98, row, str(size), GREEN)


def analysis(locale):
    s = Terminal(locale, ("Аналитика", "Analysis"), "Mint")
    t = s.t
    s.header(tab=2)

    net = number(ADDED - REMOVED)
    headline = t(f"Строки +{net}   Коммитов за активный день", f"Lines +{net}   Commits per active day")
    comparison = f"{t('Было', 'Prev.')} {number(PREVIOUS_TOTAL)} → {number(TOTAL)}"
    s.text(0, 3, f"{headline} {TOTAL / ACTIVE:.1f}    {comparison}", GREEN)
    s.text(96, 3, "1/6", s.muted)

    analysis_panels(s)
    ranked_changes(s)
    size_and_peak_days(s)
    activity_chart(s, x=52, y=11, width=46, bins=HOURS)
    weekdays = t("Пн Вт Ср Чт Пт Сб Вс", "Mon Tue Wed Thu Fri Sat Sun").split()
    activity_chart(s, x=2, y=18, width=45, bins=WEEK, weekdays=weekdays)

    filter_hint = t(
        "Без сборок, зависимостей и lock-файлов   [S] Изменить",
        "Builds, dependencies and lock files excluded   [S] Change",
    )
    s.text(0, 24, filter_hint, s.muted)
    s.footer(t("Подробнее", "Details"), "←↑↓→", t("Блок", "Panel"))
    s.save("analysis")


def analysis_panels(s):
    t = s.t
    titles = [
        t("Языки · строки", "Languages · lines"),
        t("Частые файлы · коммиты", "Frequent files · commits"),
        t("Размеры коммитов · строки", "Commit sizes · lines"),
        t("По часам", "By hour"),
        t("Дни недели", "Weekdays"),
        t("Рекордные дни", "Peak days"),
    ]
    top = 4
    available_rows = 20
    for i, title in enumerate(titles):
        row, column = divmod(i, 2)
        y = top + row * available_rows // 3
        bottom = top + (row + 1) * available_rows // 3
        width = 49 if column == 0 else 50
        s.panel(50 * column, y, width, bottom - y, f"{i+1}  {title}", focus=i == 0)


def ranked_changes(s):
    languages = [("Rust", 42.6), ("TypeScript", 27.1), ("Go", 16.8), ("Swift", 8.3)]
    files = [
        ("orbit/src/lib.rs", 92),
        ("spectrum/app.ts", 81),
        ("orbit/src/streak.rs", 76),
        ("orbit/src/main.rs", 64),
    ]

    for row, (language, file) in enumerate(zip(languages, files), 5):
        name, percent = language
        changed = round((ADDED + REMOVED) * percent / 100)
        s.text(2, row, name)
        s.rect(14, row + 0.07, 17 * percent / 100, 0.86, s.accent)
        s.right(47, row, f"{number(changed)}  {percent:>5.1f}%", GREEN)

        path, count = file
        s.text(52, row, path)
        s.right(98, row, str(count), GREEN)


def size_and_peak_days(s):
    t = s.t
    sizes = [
        (t("Среднее", "Mean"), f"{(ADDED + REMOVED) / TOTAL:.1f}"),
        (t("Медиана", "Median"), "19.0"),
        (t("Максимум", "Maximum"), "1 482"),
    ]
    for row, (name, value) in enumerate(sizes, 11):
        s.text(2, row, name)
        s.right(47, row, value, GREEN)
    s.text(2, 15, t("Добавлено", "Added"))
    s.right(47, 15, "+" + number(ADDED), GREEN)

    peak_days = sorted(DAYS, key=DAYS.get, reverse=True)[:5]
    for row, day in enumerate(peak_days, 18):
        s.text(52, row, day.isoformat())
        s.right(98, row, str(DAYS[day]), GREEN)


def activity_chart(s, x, y, width, bins, weekdays=None):
    peak_count = max(bins)
    peak = bins.index(peak_count)
    baseline = y + 3

    for i, count in enumerate(bins):
        left = x + i * width // len(bins)
        right = x + (i + 1) * width // len(bins)
        if count:
            height = 3 * count / peak_count
            color = s.hot if i == peak else s.accent
            s.rect(left, baseline - height, max(1, right - left - 1), height, color)

        if weekdays:
            s.text(left, baseline, weekdays[i], s.muted)
        elif i in (0, 6, 12, 18, 23):
            s.text(left, baseline, f"{i:02}", s.muted)

    label = weekdays[peak] if weekdays else f"{peak:02}:00"
    s.text(x, baseline + 1, s.t("Пик  ", "Peak  ") + label)
    s.right(x + width, baseline + 1, number(peak_count), GREEN)


def device(locale):
    s = Terminal(locale, ("На этом устройстве", "On this device"), "Amber")
    t = s.t
    s.header(tab=3)

    title = t("Локальные действия · reflog", "Local actions · reflog")
    s.panel(0, 3, 100, 5, title, "2025-10-04 … 2025-12-30")
    counts = [("checkout", 219), ("rebase", 54), ("reset", 13)]
    total = sum(n for _, n in counts)
    for i, (name, n) in enumerate(counts):
        x = 2 + i * 32
        s.text(x, 4, name, s.muted)
        s.text(x, 5, n, FG, bold=True)
        s.rect(x, 6.05, 30 * n / total, 0.9, GREEN)

    s.panel(0, 8, 100, 16, t("Хронология", "Timeline"), f"1/{total}", focus=True)
    timeline(s)

    warning = t(
        "История reflog может быть неполной. Старые записи удаляются.",
        "Reflog may be incomplete. Old entries can expire.",
    )
    s.text(0, 24, warning, s.hot)
    s.footer(t("Действие", "View event"))
    s.save("device")


def timeline(s):
    actions = [
        "checkout", "rebase", "checkout", "checkout", "reset", "checkout", "rebase",
        "checkout", "checkout", "checkout", "reset", "rebase", "checkout", "checkout",
    ]
    shade = {"checkout": GREEN, "rebase": s.accent, "reset": s.hot}
    for i, action in enumerate(actions):
        day_offset, slot = divmod(i, 3)
        hour = 18 - 4 * slot
        minute = (11 * i + 5) % 60
        second = (19 * i + 27) % 60
        stamp = f"2025-12-{30-day_offset} {hour:02}:{minute:02}:{second:02}"
        project = PROJECT_NAMES[(i // 2) % 5]

        selected = i == 0
        marker = "› " if selected else "  "
        text_color = BG if selected else FG
        if selected:
            s.rect(2, 9, 21, 1, s.accent)
            s.rect(34, 9, len(project), 1, s.accent)

        row = 9 + i
        s.text(2, row, marker + stamp, text_color, bold=selected)
        s.text(25, row, action, shade[action])
        s.text(34, row, project, text_color, bold=selected)
        s.text(67, row, EMAIL, s.muted)

    s.rect(98, 9, 0.2, 1, s.accent)


def plural(n, one, few, many):
    if 11 <= n % 100 <= 14:
        return many
    if n % 10 == 1:
        return one
    if 2 <= n % 10 <= 4:
        return few
    return many


def story(locale):
    s = Terminal(locale, ("Истории · Год в Git", "Stories · A year in Git"))
    t = s.t
    s.text(3, 1, "●─╮ lcommit-recap", s.accent, bold=True)
    s.center(1, "2025-01-01 – 2025-12-31", s.muted)
    s.right(97, 1, "1 / 6", FG, bold=True)

    for i in range(6):
        x = 3 + i * 95 // 6
        width = 3 + (i + 1) * 95 // 6 - x - 1
        if i == 0:
            s.rect(x, 2, width, 1, s.accent)
        else:
            s.rect(x, 2.45, width, 0.1, s.border)

    s.center(5, t("Год в Git", "A year in Git"), FG, bold=True)
    story_digits(s, str(TOTAL))

    unit = plural(TOTAL, "коммит", "коммита", "коммитов")
    days = plural(ACTIVE, "активный день", "активных дня", "активных дней")
    s.center(17, t(unit, "commits"), s.accent, bold=True)
    s.center(20, t(f"{ACTIVE} {days} / 12 проектов", f"{ACTIVE} active days / 12 projects"))
    s.center(21, t("За прошлый период — 1 240 коммитов", "Previous period — 1 240 commits"), s.muted)

    hints = [("←", ""), ("→", t("Листать", "Browse")), ("Space", t("Далее", "Next")), ("Esc", t("Итоги", "Recap"))]
    s.hotkeys(24, hints, x=28)
    s.save("story")


def story_digits(s, value):
    # Same 5×7 cells as the in-app story digits.
    digits = [
        [14, 17, 17, 17, 17, 17, 14], [4, 12, 4, 4, 4, 4, 14],
        [14, 17, 1, 2, 4, 8, 31], [30, 1, 1, 14, 1, 1, 30],
        [2, 6, 10, 18, 31, 2, 2], [31, 16, 16, 30, 1, 1, 30],
        [14, 16, 16, 30, 17, 17, 14], [31, 1, 2, 4, 8, 8, 8],
        [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 1, 14],
    ]
    pixel_cols = 2
    step = 6 * pixel_cols
    width = step * len(value) - pixel_cols
    left = (s.cols - width) // 2

    for i, digit in enumerate(value):
        x = left + i * step
        for row, bits in enumerate(digits[int(digit)]):
            for col in range(5):
                if bits & (16 >> col):
                    s.rect(x + col * pixel_cols, 8 + row, pixel_cols, 1, s.accent)


def palettes(locale):
    s = Terminal(locale, ("Цветовая палитра", "Color palette"), "Violet")
    t = s.t
    dashboard(s, dialog=True)
    x = s.modal(8, 58, 10, t("Цветовая палитра", "Color palette"), "4 / 4")
    s.text(x, 10, t("↑↓ Пример   ✓ Текущая палитра", "↑↓ Preview   ✓ Current palette"), s.muted)

    opacities = [0.55, 0.7, 0.85, 1]
    for i, palette in enumerate(PALETTES):
        y = 12 + i
        accent, hot, _, _, *levels = colors(palette)
        selected = palette == "Violet"
        if palette == "Ocean":
            s.text(x + 2, y, "✓", GREEN, bold=True)
        if selected:
            s.rect(x, y, 34, 1, accent)
            s.text(x, y, "›", BG, bold=True)

        s.text(x + 4, y, palette, BG if selected else FG, bold=selected)
        s.text(x + 34, y, "◆", accent)
        for level, shade in enumerate(levels):
            s.rect(x + 37 + level * 2, y, 2, 1, shade, opacity=opacities[level])
        s.rect(x + 47, y + 0.43, 1, 0.14, hot)
        s.text(x + 50, y, "+", GREEN)
        s.text(x + 52, y, "−", RED)

    hints = [("Enter", t("Выбрать", "Select")), ("Esc", t("Отмена", "Cancel")), ("↑↓", t("Пример", "Preview"))]
    s.hotkeys(s.footer_row, hints)
    s.save("palettes")


def updates(locale):
    s = Terminal(locale, ("Обновление lcommit-recap", "Update lcommit-recap"))
    t = s.t
    dashboard(s, update=True)
    title = t("Обновление lcommit-recap", "Update lcommit-recap")
    x = s.modal(3, 62, 19, title, "Stable", margin=0)

    s.text(x, 4, "v0.4.0  →  v0.4.1   macos-universal.pkg", s.accent, bold=True)
    s.text(x, 5, t("Доступна новая версия", "New version available"))
    s.text(x, 6, t("Последняя проверка", "Last check") + "  2026-01-08 16:42", s.muted)

    signature = t("Подпись проверена", "Signature verified")
    s.text(x, 8, f"2026-01-08   6.4 MiB   {signature}", GREEN)
    s.text(x, 9, t("• Ускорена загрузка больших патчей.", "• Large patches load faster."), s.muted)
    s.text(x, 10, t("• Исправлено выравнивание дат в календаре.", "• Fixed date alignment in the calendar."), s.muted)

    options = [
        t("Скачать и установить", "Download and install"),
        t("Что нового", "What's new"),
        t("Напомнить через сутки", "Remind me tomorrow"),
        t("Пропустить эту версию", "Skip this version"),
        t("Проверить сейчас", "Check now"),
        t("Открыть GitHub Release", "Open GitHub Release"),
        t("Закрыть", "Close"),
    ]
    s.rect(x, 14, len(options[0]) + 3, 1, s.accent)
    s.text(x, 14, "› " + options[0], BG, bold=True)
    for row, option in enumerate(options[1:], 15):
        s.text(x + 2, row, option)

    hints = [("Enter", t("Выбрать", "Select")), ("Esc", t("Закрыть", "Close")), ("↑↓", t("Выбор", "Select"))]
    s.hotkeys(s.footer_row, hints)
    s.save("updates")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for language in ("ru", "en"):
        tour(language)
        projects(language)
        analysis(language)
        device(language)
        story(language)
        palettes(language)
        updates(language)
