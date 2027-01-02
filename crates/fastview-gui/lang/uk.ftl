# Українська (shipped).
language-name = Українська

ribbon-group-file = Файл
ribbon-group-diagrams = Діаграми
ribbon-group-view = Вигляд осцилограми
ribbon-group-editing = Редагування
ribbon-group-analysis = Аналіз РЗА

tooltip-coming-later = З'явиться в наступних версіях

channels-selected =
    { $count ->
        [one] Вибрано { $count } канал
        [few] Вибрано { $count } канали
       *[other] Вибрано { $count } каналів
    }

# --- The ribbon, its tooltips, the print preview ribbon and the application menu (layout work, unit f) ---


# Ribbon: label of the vector diagram big button (button 5).
ribbon-label-vector = Векторна

# Ribbon: label of the frequency diagram big button (button 6).
ribbon-label-frequency = Частотна

# Ribbon: label of the impedance diagram big button (button 7).
ribbon-label-rx = R/X

# Ribbon: label of the differential diagram big button (button 8).
ribbon-label-differential = Диференц.

# Ribbon: label of the channels big button (button 9).
ribbon-label-channels = Канали

# Ribbon: label of the Create big button (button 38).
ribbon-label-create = Створити

# Ribbon: small button 10, hide / show analog channels (the drawn text in both languages).
ribbon-hide-analog = -A

# Ribbon: small button 11, hide / show discrete channels.
ribbon-hide-discrete = -D

# Ribbon: small button 12, hide / show unchanging channels.
ribbon-hide-unchanged = -C

# Ribbon: the slider's primary-values label (button 13), small text.
ribbon-primary = Prim.

# Ribbon: the slider's secondary-values label (button 13), small text.
ribbon-secondary = Sec.

# Ribbon: small button 14, transformation ratios; the letters after the first are drawn as small offset text.
ribbon-ratio = Kст

# Ribbon: small button 15, two lines of 8 px text (one word to a line).
ribbon-instant-values =
    Instant
    Values

# Ribbon: small button 16, RMS values of the selected channels.
ribbon-rms-mode = RMS

# Ribbon: small button 17, harmonics settings (not built yet).
ribbon-dft = DFT

# Ribbon: small button 18, two lines (one word to a line).
ribbon-minmax =
    Min
    Max

# Ribbon: small button 19, the RMS row of every channel.
ribbon-rms-row = RMS

# Ribbon: small button 20, the first-harmonic row of every channel.
ribbon-h1 = H₁

# Ribbon: small button 21, remove the DC component.
ribbon-remove-dc = -DC

# Ribbon: small button 22, invert the selected channels.
ribbon-invert = -1

# Ribbon: small button 23, the value range row (not built yet).
ribbon-lim = Lim.

# Tooltip title: File.
tip-file-title = Файл

# Tooltip sentence: File.
tip-file-desc = Відкрити меню файлу: відкриття, збереження, друк, налаштування.

# Tooltip title: Undo (Ctrl+Z).
tip-undo-title = Скасувати (Ctrl+Z)

# Tooltip sentence: Undo (Ctrl+Z).
tip-undo-desc = Скасувати останню дію.

# Tooltip title: Redo (Ctrl+Y).
tip-redo-title = Повернути (Ctrl+Y)

# Tooltip sentence: Redo (Ctrl+Y).
tip-redo-desc = Повторити останню скасовану дію.

# Tooltip title: Save (Ctrl+S).
tip-save-title = Зберегти (Ctrl+S)

# Tooltip sentence: Save (Ctrl+S).
tip-save-desc = Зберегти набір параметрів осцилограми у файл .set поруч із нею. Сама осцилограма не змінюється.

# Tooltip title: Save as (Ctrl+Shift+S), a menu item.
tip-save-as-title = Зберегти як… (Ctrl+Shift+S)

# Tooltip sentence: Save as (Ctrl+Shift+S).
tip-save-as-desc = Створити нову осцилограму: розрахункові та вставлені канали стають її власними, решта записується в набір параметрів .set.

# Tooltip title: Vector diagram.
tip-vector-title = Векторна діаграма

# Tooltip sentence: Vector diagram.
tip-vector-desc = Показати векторну діаграму; кожне наступне натискання додає ще одну.

# Tooltip title: Frequency diagram.
tip-frequency-title = Частотна діаграма

# Tooltip sentence: Frequency diagram.
tip-frequency-desc = Показати частотну діаграму; кожне наступне натискання додає ще одну.

# Tooltip title: R/X diagram.
tip-rx-title = Діаграма R/X

# Tooltip sentence: R/X diagram.
tip-rx-desc = Показати діаграму повних опорів (R/X); кожне наступне натискання додає ще одну.

# Tooltip title: Differential diagram.
tip-differential-title = Диференціальна діаграма

# Tooltip sentence: Differential diagram.
tip-differential-desc = Показати диференціальну характеристику; кожне наступне натискання додає ще одну.

# Tooltip title: Channels.
tip-channels-title = Канали

# Tooltip sentence: Channels.
tip-channels-desc = Вибрати, які канали показувати, і задати їхній вигляд.

# Tooltip title: Analog channels (-A).
tip-hide-analog-title = Аналогові канали (-A)

# Tooltip sentence: Analog channels (-A).
tip-hide-analog-desc = Сховати або показати всі аналогові канали.

# Tooltip title: Discrete channels (-D).
tip-hide-discrete-title = Дискретні канали (-D)

# Tooltip sentence: Discrete channels (-D).
tip-hide-discrete-desc = Сховати або показати всі дискретні канали.

# Tooltip title: Unchanging channels (-C).
tip-hide-unchanged-title = Незмінні канали (-C)

# Tooltip sentence: Unchanging channels (-C).
tip-hide-unchanged-desc = Сховати канали, значення яких не змінюються в записі; повторне натискання показує їх.

# Tooltip title: Primary / secondary values.
tip-values-title = Первинні / вторинні значення

# Tooltip sentence: Primary / secondary values.
tip-values-desc = Перемкнути значення каналів між первинними та вторинними.

# Tooltip title: Transformation ratios.
tip-ratio-title = Коефіцієнти трансформації

# Tooltip sentence: Transformation ratios.
tip-ratio-desc = Задати коефіцієнти трансформації каналів.

# Tooltip title: Instantaneous values.
tip-instant-title = Миттєві значення

# Tooltip sentence: Instantaneous values.
tip-instant-desc = Показувати для вибраних каналів миттєві значення.

# Tooltip title: RMS values.
tip-rms-mode-title = Середньоквадратичні значення

# Tooltip sentence: RMS values.
tip-rms-mode-desc = Показувати для вибраних каналів середньоквадратичні значення.

# Tooltip title: Harmonics settings (DFT).
tip-dft-title = Налаштування гармонік (DFT)

# Tooltip sentence: Harmonics settings (DFT).
tip-dft-desc = Вікно налаштувань гармонік.

# Tooltip title: Minimum and maximum.
tip-minmax-title = Мінімум і максимум

# Tooltip sentence: Minimum and maximum.
tip-minmax-desc = Додати до всіх каналів рядки мінімуму та максимуму.

# Tooltip title: RMS value.
tip-rms-row-title = Середньоквадратичне значення

# Tooltip sentence: RMS value.
tip-rms-row-desc = Додати до всіх каналів рядок середньоквадратичного значення.

# Tooltip title: First harmonic.
tip-h1-title = Перша гармоніка

# Tooltip sentence: First harmonic.
tip-h1-desc = Додати до всіх каналів рядок значення першої гармоніки.

# Tooltip title: Remove DC component.
tip-remove-dc-title = Прибрати постійну складову

# Tooltip sentence: Remove DC component.
tip-remove-dc-desc = Прибрати постійну складову з вибраних каналів.

# Tooltip title: Invert.
tip-invert-title = Інвертувати

# Tooltip sentence: Invert.
tip-invert-desc = Інвертувати вибрані канали.

# Tooltip title: Display limits.
tip-lim-title = Границі відображення

# Tooltip sentence: Display limits.
tip-lim-desc = Задати верхню й нижню границі, у яких намальовано вибрані канали.

# Tooltip title: Vertical visor 1.
tip-visor-v1-title = Вертикальний візир 1

# Tooltip sentence: Vertical visor 1.
tip-visor-v1-desc = Показати або сховати вертикальний візир 1 (ліва кнопка миші на графіку).

# Tooltip title: Vertical visor 2.
tip-visor-v2-title = Вертикальний візир 2

# Tooltip sentence: Vertical visor 2.
tip-visor-v2-desc = Показати або сховати вертикальний візир 2 (права кнопка миші на графіку).

# Tooltip title: Vertical visor 3.
tip-visor-v3-title = Вертикальний візир 3

# Tooltip sentence: Vertical visor 3.
tip-visor-v3-desc = Показати або сховати вертикальний візир 3.

# Tooltip title: Horizontal visor 1.
tip-visor-h1-title = Горизонтальний візир 1

# Tooltip sentence: Horizontal visor 1.
tip-visor-h1-desc = Показати або сховати горизонтальний візир 1 (Shift + ліва кнопка миші на графіку).

# Tooltip title: Horizontal visor 2.
tip-visor-h2-title = Горизонтальний візир 2

# Tooltip sentence: Horizontal visor 2.
tip-visor-h2-desc = Показати або сховати горизонтальний візир 2 (Shift + права кнопка миші на графіку).

# Tooltip title: Bind visors.
tip-bind-title = Прив'язка візирів

# Tooltip sentence: Bind visors.
tip-bind-desc = Горизонтальні візири стають на найближчий пік каналу, максимум або мінімум (Alt: без прив'язки).

# Tooltip title: Interval mark.
tip-interval-title = Мітка інтервалу

# Tooltip sentence: Interval mark.
tip-interval-desc = Позначити та прокоментувати ділянку осцилограми.

# Tooltip title: Time mark.
tip-time-mark-title = Мітка часу

# Tooltip sentence: Time mark.
tip-time-mark-desc = Прокоментувати момент часу.

# Tooltip title: Text mark.
tip-text-mark-title = Текстова мітка

# Tooltip sentence: Text mark.
tip-text-mark-desc = Додати на осцилограму текстову мітку.

# Tooltip title: Zoom in vertically.
tip-zoom-v-in-title = Збільшити по вертикалі

# Tooltip sentence: Zoom in vertically.
tip-zoom-v-in-desc = Збільшити висоту вибраних каналів або всіх, якщо нічого не вибрано (Alt + колесо миші).

# Tooltip title: Zoom out vertically.
tip-zoom-v-out-title = Зменшити по вертикалі

# Tooltip sentence: Zoom out vertically.
tip-zoom-v-out-desc = Зменшити висоту вибраних каналів або всіх, якщо нічого не вибрано (Alt + колесо миші).

# Tooltip title: Zoom in horizontally.
tip-zoom-h-in-title = Збільшити по горизонталі

# Tooltip sentence: Zoom in horizontally.
tip-zoom-h-in-desc = Розтягнути осцилограму за часом (Ctrl + колесо миші). Ctrl + права кнопка миші: виділити відрізок часу.

# Tooltip title: Zoom out horizontally.
tip-zoom-h-out-title = Зменшити по горизонталі

# Tooltip sentence: Zoom out horizontally.
tip-zoom-h-out-desc = Стиснути осцилограму за часом (Ctrl + колесо миші).

# Tooltip title: Channel area scale.
tip-scale-title = Масштаб області каналів

# Tooltip sentence: Channel area scale.
tip-scale-desc = Масштаб області каналів разом зі шрифтами.

# Tooltip title: Create.
tip-create-title = Створити

# Tooltip sentence: Create.
tip-create-desc = Швидкий аналіз: створити розрахункові канали за формулами.

# Tooltip title: Copy (Ctrl+C).
tip-copy-title = Копіювати (Ctrl+C)

# Tooltip sentence: Copy (Ctrl+C).
tip-copy-desc = Копіювати вибрані канали для об'єднання.

# Tooltip title: Paste (Ctrl+V).
tip-paste-title = Вставити (Ctrl+V)

# Tooltip sentence: Paste (Ctrl+V).
tip-paste-desc = Вставити скопійовані канали для об'єднання.

# Tooltip title: Synchronisation.
tip-sync-title = Синхронізація

# Tooltip sentence: Synchronisation.
tip-sync-desc = Синхронізувати записи за часом.

# Tooltip title: Protection analysis.
tip-analysis-title = Аналіз РЗА

# Tooltip sentence: Protection analysis.
tip-analysis-desc = Аналіз релейного захисту та автоматики.

# Tooltip title: Back.
tip-preview-back-title = Назад

# Tooltip sentence: Back.
tip-preview-back-desc = Закрити попередній перегляд і повернутися до осцилограми.

# Tooltip title: Print.
tip-preview-print-title = Друк

# Tooltip sentence: Print.
tip-preview-print-desc = Надрукувати документ.

# Tooltip title: Zoom in.
tip-preview-zoom-in-title = Збільшити

# Tooltip sentence: Zoom in.
tip-preview-zoom-in-desc = Збільшити масштаб перегляду.

# Tooltip title: Zoom out.
tip-preview-zoom-out-title = Зменшити

# Tooltip sentence: Zoom out.
tip-preview-zoom-out-desc = Зменшити масштаб перегляду.

# Tooltip title: Number of pages.
tip-preview-pages-title = Кількість сторінок

# Tooltip sentence: Number of pages.
tip-preview-pages-desc = Показувати одну або дві сторінки.

# Tooltip title: Previous page.
tip-preview-prev-title = Попередня сторінка

# Tooltip sentence: Previous page.
tip-preview-prev-desc = Перейти до попередньої сторінки.

# Tooltip title: Next page.
tip-preview-next-title = Наступна сторінка

# Tooltip sentence: Next page.
tip-preview-next-desc = Перейти до наступної сторінки.

# Tooltip of a ribbon group collapsed into one drop-down (narrow window); its title is the group's name.
tip-collapsed-desc = Показати кнопки групи.

# Print preview ribbon: label of the big button that closes the preview (where File is).
preview-back = Назад

# Print preview ribbon: label of the Print big button.
preview-print = Друк

# Print preview ribbon: label of the zoom-in big button.
preview-zoom-in = Збільшити

# Print preview ribbon: label of the zoom-out big button.
preview-zoom-out = Зменшити

# Print preview ribbon: label of the page-count button while two pages show (it switches to one); two lines.
preview-one-page =
    Одна
    сторінка

# Print preview ribbon: label of the page-count button while one page shows (it switches to two); two lines.
preview-two-pages =
    Дві
    сторінки

# Print preview ribbon: label of the previous-page button; two lines.
preview-prev =
    Попередня
    сторінка

# Print preview ribbon: label of the next-page button; two lines.
preview-next =
    Наступна
    сторінка

# Keytips of the File menu (F10, F): one Latin letter each, unique among the menu's keys.
keytip-menu-open = O
keytip-menu-save = S
keytip-menu-save-as = A
keytip-menu-explorer = E
keytip-menu-print = P
keytip-menu-print-menu = W
keytip-menu-extras = X
keytip-menu-about = B
keytip-menu-file-params = R
keytip-menu-comments = C
keytip-menu-load-settings = L
keytip-menu-settings = T
keytip-menu-close = Q

# The application menu: an item (252 wide column).
menu-open = Відкрити…
menu-save = Зберегти
menu-save-as = Зберегти як…
menu-explorer = Провідник
menu-print = Друк
menu-file-params = Параметри файлу…
menu-comments = Коментарі
menu-load-settings = Завантажити набір параметрів…
menu-settings = Налаштування
menu-close = Закрити
menu-extras = Додатково

# The application menu: header of the right column.
menu-recent-title = Останні документи
menu-print-title = Попередній перегляд і друк документа
menu-extras-title = Додатково

# The application menu, the Print page: a command and its explanation.
menu-page-setup = Параметри сторінки
menu-page-setup-desc = Зміна параметрів сторінки
menu-preview = Попередній перегляд
menu-preview-desc = Перегляд документа на всю сторінку
menu-print-doc = Друк
menu-print-doc-desc = Друк активного документа
menu-save-pdf = Зберегти у PDF…
menu-save-pdf-desc = Збереження активного документа у файл PDF

# The application menu, the More page: a command.
menu-demo = Демо-осцилограма
menu-export-csv = Експорт каналів у CSV…
menu-archive = Архів осцилограми (.zip)…
menu-open-fvb = Бібліотека характеристик .fvb…
menu-channel-map = Ролі каналів Ua…Ic…
menu-export-image = Експорт зображення вікна (PNG)…
menu-about = Про програму…
# The channel area: a lane's header, the time ruler and the visor badges.
# The stat rows under a channel's name (kept short: the row is 20 high).
lane-toggle-dc = -DC
lane-toggle-invert = -1
lane-toggle-rms = RMS
lane-chip-ratio = K
lane-chip-harmonic = H{ $n }
lane-chip-harmonic-percent = H{ $n } %
lane-working = Обчислюється…
lane-chip-adc = #
lane-stat-rms = RMS:
lane-stat-h1 = H1:
lane-stat-min = Min:
lane-stat-max = Max:
lane-marker-dc-tip = Вимкнути видалення постійної складової
lane-marker-invert-tip = Вимкнути інверсію каналу
lane-marker-rms-tip = Вимкнути показ діючого значення (RMS)
# The unit after every label of the time ruler.
unit-us = мкс
unit-ms = мс
unit-s = с
# The badges of the vertical visors 1-3 and the horizontal visors 1-2.
visor-v1 = В1
visor-v2 = В2
visor-v3 = В3
visor-h1 = ГВ1
visor-h2 = ГВ2

# The status bar (design 3.5). A field per shown visor; the label ends with a colon, the value follows in monospace.
status-v-visor = Верт. візор { $n }:
status-v-interval = Верт. інтервал:
status-h-visor = Г. візор { $n }:
status-h-interval = Г. інтервал:

# The rows of the status bar's right-click menu (what the field is called without its colon).
status-menu-v-visor = Верт. візор { $n }
status-menu-v-interval = Верт. інтервал
status-menu-h-visor = Г. візор { $n }
status-menu-h-interval = Г. інтервал
status-config-title = Рядок стану

# The time units after a vertical visor's value.
status-unit-us = мкс
status-unit-ms = мс
status-unit-s = с

# The message at the right end of the status bar when nothing else is said.
status-ready = Готово

# The same place while records are being opened: the files' names, then with the part done in whole percent.
status-opening = Відкривається: { $names }…
status-opening-percent = Відкривається: { $names }… { $percent } %
# For long names: in place of $names the first of several files ($name, perhaps cut) and how many others there are.
status-opening-more = { $name } і ще { $count }
# Where there is no room for a name.
status-opening-short = { $percent } %

# The tooltip of the close button on a record tab.
tab-close = Закрити

# The tooltip of a record tab with a dot, under the record's name.
tab-unsaved = Є незбережені зміни.

# --- The language choice, user languages and bundled data (layout work, unit k) ---

# The Settings dialog: the label of the language choice. The same two words in every language, so that the choice can be
# found in a language one cannot read.
settings-language = Мова / Language:

# The application menu, the More page: writes the translator's template and opens its folder.
menu-language-template = Створити шаблон мови…

# The status line after the template was written ({ $path } is the folder it is in).
language-template-written = Шаблон мови записано в { $path }
language-template-failed = Не вдалося записати шаблон мови: { $message }
# The reason when the program has no settings folder.
language-template-no-folder = немає теки налаштувань

# The status line when a language file of the user has errors (the valid keys of the file are still used).
language-load-issues =
    { $count ->
        [one] Файли мов: { $count } помилка ({ $file }: { $message })
        [few] Файли мов: { $count } помилки (перша: { $file }: { $message })
       *[other] Файли мов: { $count } помилок (перша: { $file }: { $message })
    }

# --- Dialogs, the About window, app messages (language work, unit j3) ---

# Common dialog button.
btn-ok = ОК

# Common dialog button.
btn-cancel = Скасувати

# Common dialog button.
btn-close = Закрити

# The Yes button of a question box; its first letter is the keyboard mnemonic.
btn-yes = Так

# The No button of a question box; its first letter is the keyboard mnemonic.
btn-no = Ні

# Title of the progress window while a record loads.
loading-title = Завантаження осцилограми

# Title of the window that assigns channels to the phase roles.
chanmap-title = Ролі каналів Ua…Ic (доповнення CASTOR)

chanmap-none-active = Немає активної осцилограми.

chanmap-currents = Струми

chanmap-calc-ib = Розрахувати Ib за Ia та Ic (мережі з ізольованою нейтраллю)

chanmap-voltages = Напруги (фазні)

chanmap-note = Призначення використовується в усіх розрахунках: симетричні складові, опори, векторна та кругова діаграми.

about-version = Версія { $version }

about-site = Сайт проєкту:

about-feedback = Зворотний зв’язок:

about-close = Закрити ×

# The About window, first line under the name.
about-line-1 = Перегляд і аналіз осцилограм COMTRADE

splash-line-1 = Програма для перегляду й аналізу осцилограм

splash-line-2 = у форматі COMTRADE

# Entry of a channel-role list meaning "no channel".
role-none = — немає —

# The empty block at the head of the characteristic blocks list.
block-none = Немає

# Name of the built-in characteristics library.
source-builtin = library.fvb (вбудована)

status-library-loaded = Завантажено бібліотеку: { $name }

status-library-error = Помилка завантаження .fvb: { $error }

status-demo-error = Демо: { $error }

error-read-file = Помилка читання файлу { $path }

# The question before a very large record is opened. The memory is in gigabytes.
large-record =
    Файл { $name } дуже великий.
    Відліків на канал: { $samples }; каналів: аналогових { $analog }, дискретних { $digital }.
    Щоб відкрити його, потрібно приблизно { $memory } ГБ пам’яті.
    Якщо пам’яті не вистачить, програма завершиться і незбережені зміни буде втрачено.
    Відкрити файл?

# Open-file filter; the patterns in brackets are file syntax.
filter-records-all = Осцилограми (*.cfg, *.cff, *.sto)

filter-records-cfg = Осцилограми COMTRADE (*.cfg)

filter-records-cff = Осцилограми COMTRADE'13 (*.cff)

filter-records-sto = Осцилограми Configurator-MT (*.sto)

filter-all-files = Усі файли (*.*)

status-no-record-export = Немає осцилограми для експорту.

status-exported = Експортовано до { $path }

status-export-error = Помилка експорту: { $error }

status-no-record-archive = Немає осцилограми для архівування.

status-archived = Архів збережено: { $path }

# $size: the gigabytes the archive would have.
archive-too-large = Архів не збережено: він мав би { $size } ГБ, а файл .zip вміщує менше ніж 4 ГБ. Передайте файли осцилограми без архіву.

# After the archive is written. $notes: what its files do not keep, a line each.
archive-notes =
    Архів збережено, але не все з цієї вкладки вдалося в нього записати:
    { $notes }
# $names: channels.
archive-note-angle = Кут каналів { $names } втрачено: канали, з яких їх обчислено, видалено, і формули для них уже немає.

status-no-record-image = Немає осцилограми для друку / експорту зображення.

status-image-preparing = Готується зображення…

status-load-first = Спочатку завантажте осцилограму.

# After an undo or a redo: the channels that got other names, as «Ub» → «Ub_2», a comma between them.
status-renamed = Перейменовано, бо таку назву вже має інший канал: { $names }

# An undo or a redo of a rename that is not done: the name has a quote mark or an open bracket in it.
status-name-kept = Назву каналу не змінено: формули, у яких він є, не можуть містити іншої.

status-image-saved = Зображення збережено: { $path }

status-image-error = Помилка збереження зображення: { $error }

# --- Channel dialogs, colours, comments, windows, page setup, merge ---

# Message box: a rename to a name another channel has.
chan-name-taken = Таке ім’я каналу вже використовується.

# A rename refused: the channel is used in formulas, which could not say the new name.
chan-name-in-formula = Цей канал є у формулах, тож його назва не може містити лапок (") чи незакритої дужки ([).

# Title of the channel display window.
chan-title = Відображення каналів

# Header of the first column of the channel display window.
chan-col-channels = Канали

# Headers of the channel display window's name-format columns: one letter each, drawn bold / italic / underlined
# (the tooltip is the toggle's full name, cmenu-name-bold / -italic / -underline).
chan-col-bold = Ж

chan-col-italic = К

chan-col-underline = П

# Header of the channel display window's name-colour column: one letter over a colour bar.
chan-col-name-color = А

# Tooltip of that header.
chan-col-name-color-tip = Колір назви

# Tooltip of the header of the channel display window's curve-colour column (a curve over a colour bar).
chan-col-curve-color-tip = Колір графіка

# The toggle above the channel display window's column headers (an "Aa" icon before it): shows or hides the
# formatting columns.
chan-formatting = Форматування

# Tooltip of that toggle.
chan-formatting-tip = Показати або сховати стовпці форматування: Ж К П, колір графіка, колір назви

ratios-title = Коефіцієнти трансформації

ratios-col-channel = Канал

ratios-col-primary = Первинне значення

ratios-col-secondary = Вторинне значення

# Title of the colour chooser.
color-title = Кольори

color-tab-normal = Звичайні

color-tab-spectrum = Спектр

color-colors = Кольори:

# The button that picks a colour from the screen.
color-pick = Вибір...

color-new = Новий

color-current = Поточний

color-hue = Відтінок:

color-saturation = Насиченість:

color-lightness = Яскравість:

color-red = Червоний:

color-green = Зелений:

color-blue = Синій:

comment-title = Коментарі до діаграми

# Info text of a moment comment; { $since } is a duration.
comment-info-moment =
    { $text }
    
    Час: { $time }
    Від початку ОСЦ: { $since }

comment-info-level =
    { $text }
    
    Рівень: { $value }

comment-info-duration =
    { $text }
    
    Тривалість: { $duration }

windows-title = Вікна

windows-choose = Вибрати вікно:

windows-activate = Активувати

windows-save = Зберегти

windows-close = Закрити вікна

windows-cascade = Каскадом

windows-horizontal = Горизонтально

windows-vertical = Вертикально

windows-minimize = Згорнути

# Caption of the page setup dialog and its message boxes.
pagesetup-caption = Параметри сторінки

pagesetup-no-printer = Для параметрів сторінки потрібен принтер. Встановіть принтер у Windows.

# { $code } is the system error code in hexadecimal.
pagesetup-failed = Не вдалося відкрити параметри сторінки (помилка { $code }).

merge-clip-failed = Не вдалося записати до буфера обміну.

merge-no-channels-copy = Не вибрано канали для копіювання.

merge-pick-channels = Виберіть канали

# Name given to a pasted channel; it is written into the record.
merge-pasted-name = { $name } (вст.)

merge-method-start = За часом початку запису

merge-method-fault = За аварійною складовою

merge-method-prefault = За доаварійним режимом

merge-sync = Синхронізація

merge-join = Об’єднати

merge-too-large = Об’єднання неможливе: об’єднана осцилограма завелика і не вмістилася б у пам’ять. Вона мала б відліків на канал: { $samples } (тривалість { $seconds } с, частота дискретизації { $rate } Гц), а для такої кількості каналів межа — { $max }. Частоти дискретизації: осцилограми — { $base } Гц, вставлених каналів — { $pasted } Гц. Вставлені канали залишилися необ’єднаними, вставку можна скасувати.

merge-bad-rate = Об’єднання неможливе: не вдається визначити довжину об’єднаної осцилограми — пошкоджено частоту дискретизації або час відліків. Частоти дискретизації: осцилограми — { $base } Гц, вставлених каналів — { $pasted } Гц. Вставлені канали залишилися необ’єднаними, вставку можна скасувати.

merge-channel-1 = Канал 1

merge-channel-2 = Канал 2

# --- Channel menus, scroll bars, the diagram menus and dialogs (language work, unit j3) ---

# The scroll bar context menu (the system words it in its own language).
scroll-here = Прокрутити сюди

scroll-top = Угору

scroll-bottom = Униз

scroll-page-up = Сторінка вгору

scroll-page-down = Сторінка вниз

scroll-up = Прокрутити вгору

scroll-down = Прокрутити вниз

scroll-left-edge = До лівого краю

scroll-right-edge = До правого краю

scroll-page-left = Сторінка ліворуч

scroll-page-right = Сторінка праворуч

scroll-left = Прокрутити ліворуч

scroll-right = Прокрутити праворуч

# Message box: combining channels of different units.
msg-combine-units =
    Об’єднання неможливе.
    У каналів різні одиниці вимірювання.

# Message box: combining channels of different sampling rates.
msg-combine-rates = Вибрані канали мають різну частоту

# The display limits' window: its title, a quantity's heading (another one's is its unit) and the two fields under
# it.
limits-title = Границі відображення

quantity-voltage = Напруга

quantity-current = Струм

quantity-none = Без одиниці виміру

quantity-adc = Відліки АЦП

limits-upper = Верхня границя

limits-lower = Нижня границя

# The channel context menu: the captions of its three rows of buttons.
cmenu-group-values = Значення

cmenu-group-diagrams = Діаграми

cmenu-group-name = Назва і колір

# The buttons' texts, short: the values the channels are shown in.
cmenu-btn-instant = Миттєві

cmenu-btn-rms = RMS

cmenu-btn-dft = DFT

cmenu-btn-dc = -DC

cmenu-btn-invert = −1

cmenu-btn-adc = АЦП

# The diagrams that the channels are on.
cmenu-btn-freq = Частотна

cmenu-btn-vector = Векторна

cmenu-btn-circle = Кругова

# The name's format, one letter each (bold, italic, underlined), its colour and the curve's.
cmenu-btn-bold = Ж

cmenu-btn-italic = К

cmenu-btn-underline = П

cmenu-btn-name-color = Назва

cmenu-btn-plot-color = Графік

# The buttons' tips.
cmenu-instant = Миттєві значення

cmenu-rms = Середньоквадратичні значення

cmenu-h1 = Перша гармоніка

cmenu-remove-dc = Видалити постійну складову

cmenu-invert = Інвертувати

cmenu-adc = Відображати у відліках АЦП

cmenu-on-freq = Відображати на частотній діаграмі

cmenu-on-vector = Відображати на векторній діаграмі

cmenu-on-circle = Відображати на круговій діаграмі

cmenu-name-bold = Жирний

cmenu-name-italic = Курсив

cmenu-name-underline = Підкреслений

cmenu-name-color = Колір назви…

cmenu-plot-color = Колір графіка…

# The last row of the list of several diagrams of one type: the channels on all of them; when they are, off them all.
cmenu-on-all = На всіх

cmenu-on-none = На жодній

# What is done with the channels.
cmenu-rename = Перейменувати…

cmenu-combine = Сумістити канали

cmenu-split = Роз’єднати канали

cmenu-copy-merge = Копіювати

cmenu-paste-merge = Вставити

# The lane's height and its display limits go.
cmenu-reset-zoom = Повернути до початкового стану

cmenu-hide = Приховати

# The Delete key, beside a command in a menu.
key-delete = Delete

# The channel menu, and the menu of a row of the channels' window: a copy of each selected channel, below it; $count is how many they are.
cmenu-duplicate =
    { $count ->
        [1] Дублювати
       *[other] Дублювати ({ $count })
    }

# The channel menu, and the menu of a row of the channels' window: deletes the selected channels; $count is how many they are.
cmenu-delete =
    { $count ->
        [1] Видалити
       *[other] Видалити ({ $count })
    }

# The question before channels are deleted that others are computed from or are copies of. $gone: the names of the channels to be deleted, $over: of those that depend on them (each up to a few lines). The buttons: btn-keep, btn-delete-too, btn-cancel.
delete-dependents =
    Від каналів, які буде видалено, залежать інші.

    Буде видалено:
    { $gone }

    Залежать від них:
    { $over }

    Якщо їх залишити, вони стануть самостійними каналами:
    значення збережуться, а формул уже не буде.

# The last line of a list of channel names that is too long; $count is how many more there are.
delete-more = … і ще { $count }

# A button of that question: the channels computed from the deleted ones stay.
btn-keep = Залишити

# A button of that question: the channels computed from the deleted ones are deleted too.
btn-delete-too = Видалити і їх

# The time ruler context menu.
rmenu-microseconds = Мікросекунди

rmenu-milliseconds = Мілісекунди

rmenu-seconds = Секунди

rmenu-absolute = Абсолютний час

rmenu-samples = Відліки

rmenu-grid = Сітка

rmenu-diff-band = Різниця між візирами

# The context menu of a diagram comment.
kmenu-edit = Змінити коментар

# { $kind } is visor, level or area.
kmenu-lock =
    { $kind ->
        [visor] Зафіксувати візир
        [level] Зафіксувати лінію рівня
       *[area] Зафіксувати область
    }

kmenu-unlock =
    { $kind ->
        [visor] Розблокувати візир
        [level] Розблокувати лінію рівня
       *[area] Розблокувати область
    }

kmenu-delete =
    { $kind ->
        [visor] Видалити візир
        [level] Видалити лінію рівня
       *[area] Видалити область
    }

kmenu-show = Відображати коментар

kmenu-hide = Приховати коментар

kmenu-edit-level = Змінити рівень

# The rows of the diagrams' lists, and names on their toolbars.
diag-show-all = Показати всі

diag-hide-all = Приховати всі

diag-channels = Канали

diag-reload = Перезавантажити бази характеристик

diag-abs-angle = Абсолютний кут

diag-dir-only = Лише напрямок

# The button of the visors a plane reads («Візири»), and the first row of its list (the record's own visors, the default),
# which the lists of the vector and the frequency diagram have too.
diag-visors = Візири
diag-visors-record = Візири запису

# The toolbar of a diagram's window. A button's name is its label in a window of its own and its tooltip's title; `…-tip` is
# the tooltip's sentence. A drop-down's label ends with its choice («Відлік: IA»).
dw-channels-tip = Що показано; список лишається відкритим, поки ставите галочки
dw-angle = Відлік
dw-angle-tip = Абсолютний кут або канал, від якого рахуються кути
# The choice in the label of the drop-down above: angles are absolute.
dw-angle-abs = абсолютний
# In the empty circle, on the page too: why it has no arrows. { $name } is the channel the angles are counted from.
diag-no-reference = Опорний канал { $name } не має значення у цій точці
dw-visor = Візир
dw-visor-tip = За яким візиром читаються вектори
# The choice in the label of the drop-down above («Візир: як у записі», on a plane «Візири: як у записі»): the visors the
# record's view shows.
dw-visor-record = як у записі
# The tooltip's sentence ($tip) when the record hides the chosen visor, or one of the chosen pair ($hidden: «В3», «В2, В3»):
# the diagram reads the record's own ($read: «В1», on a plane «В1 / В2»).
dw-visor-hidden = { $tip }. У записі приховано: { $hidden }; діаграма читає { $read }
dw-values = Значення
dw-values-tip = Діючі значення та кути в таблицях
dw-names = Назви
dw-names-tip = Назви каналів на кінцях стрілок
dw-direction-tip = Усі стрілки однакової довжини, до краю кола
# The tables of the vector diagram.
dw-currents = Струми
dw-voltages = Напруги
# The frequency diagram's window. Its visor and values lists; the values chosen, in the button's label (the two in
# percent head the harmonics' percent column too) and in the list.
dw-freq-visor-tip = За яким візиром рахується спектр
dw-freq-values-tip = Абсолютні величини, відсотки від H1 або від RMS
dw-values-abs = абсолютні
dw-values-h1 = % від H1
dw-values-rms = % від RMS
dw-list-abs = Абсолютні величини
dw-list-h1 = % від основної гармоніки (H1)
dw-list-rms = % від діючого значення (RMS)
# Its number fields: the label in a window, the one in a narrow pane, the tooltip's sentence.
dw-periods = Періодів
dw-periods-short = T
dw-periods-tip = Скільки періодів обробляти
dw-harmonics-count = Гармонік
dw-harmonics-short = H
dw-harmonics-tip = Скільки гармонік показувати
# The sentence above with the numbers the field takes ($max: the largest), when a record is open.
dw-field-range = { $tip }: від 1 до { $max }
# A tip beside a number field while the number typed is one it does not take: its limits, with the unit when it has one.
field-limits = від { $least } до { $most }
# Its tables: the columns of the fundamental and of the RMS value, the title of the chosen channel's harmonics.
dw-h1 = H1
dw-rms = RMS
dw-harmonics = Гармоніки

# The planes' toolbar (circle and differential) and lists. `dw-values-…`: the choice in the label («Значення: Z, φ»), then
# the rows of the list.
dw-visors-tip = Між якими візирами будується траєкторія
dw-plane-values-tip = Значення каналів біля візира { $visor } у таблиці
dw-values-none = немає
dw-values-polar = Z, φ
dw-values-reim = R + jX
dw-values-hide = Не показувати
dw-values-polar-row = Z, φ – діюче значення та кут
dw-values-reim-row = R + jX – дійсна та уявна частини
dw-between = Між візирами
dw-between-tip = Лише ділянка траєкторії між візирами
dw-reset = Повернення
dw-reset-tip = Показувати й характеристики повернення
dw-plane-names-tip = Назви каналів біля візира { $visor }
dw-pair-rx = Створити пару R / X…
dw-pair-diff = Створити пару Iдиф / Iгальм…
# The panel with the protection characteristics, and the toggle that shows it beside a docked diagram.
dw-chars = Характеристики
dw-chars-tip = Панель характеристик збоку від діаграми
dw-chars-no-room = Для панелі характеристик замало місця: розширте діаграму
dw-reload = Оновити
# Under a plane: what a cell of its grid is worth («Клітинка 2 Ом · 25 Вт»).
dw-cell = Клітинка { $value }

# Tooltips of the buttons under a plane.
dtool-show-drawn = Показати все

dtool-zoom-in = Збільшити масштаб

dtool-zoom-out = Зменшити масштаб

dtool-up = Зсув угору

dtool-down = Зсув униз

dtool-left = Зсув ліворуч

dtool-right = Зсув праворуч

diag-error-int = Введіть ціле число.

# The axis label of the restraint current on the differential diagram.
diag-axis-restraint = Iгальм

# The axis label of the differential current on the differential diagram.
diag-axis-diff = Iдиф

# An axis end label: name, value and unit.
diag-axis-value = { " " }{ $axis }: { $value } { $unit }

pair-title-diff = Задати відповідність між диференційним і гальмівним струмами

pair-title-rx = Задати відповідність між активним і реактивним опорами

pair-left-diff = Диференційний струм

pair-right-diff = Гальмівний струм

pair-left-rx = Активний опір

pair-right-rx = Реактивний опір

btn-add = Додати

btn-delete = Видалити

# The scale-box text of the differential diagram: value and unit.
diag-axis-value-bare = { " " }{ $value } { $unit }

# --- Printing: dialogs, headers, status window (language work, unit j3) ---

# Message box of the page setup.
print-margins-refused =
    Поля перекриваються або виходять за межі сторінки.
    Вкажіть інші розміри полів.

print-page-one = Стор. { $page }

print-pages = Сторінки { $first }-{ $last }

# The "Print at 100 %" checkbox of the print dialog and the print window.
print-at-100 = Друкувати в масштабі 100 %

# The five "Diagram" ticks of the print dialog and the print window.
print-tick-oscillogram = Осцилограма

print-tick-frequency = Частотна діаграма

print-tick-vector = Векторна діаграма

print-tick-circle = Кругова діаграма

print-tick-differential = Диференційна діаграма

print-failed = Не вдалося запустити завдання друку.

print-pdf-creating = Створення PDF…

print-pdf-error = Помилка створення PDF: { $error }

print-saved = Збережено: { $path }

print-write-error = Помилка запису: { $error }

pdf-paper = { $name } ({ $w } × { $h } мм)

pdf-title = Зберегти в PDF

pdf-group-pages = Сторінки

pdf-all = Усі

pdf-pages-colon = Сторінки:

pdf-hint = Усього сторінок: { $total }. Діапазон, наприклад 2-3,9-11.

pdf-group-paper = Папір

print-title = Друк

print-group-printer = Принтер

print-name = Назва:

print-properties = Властивості...

print-state = Стан

print-type = Тип:

print-place = Розташування:

print-comment = Коментар:

print-page-setup = Параметри сторінки

print-preview = Попередній перегляд

print-group-diagram = Діаграма

pagesetup-group-paper = Папір

pagesetup-size = Розмір:

pagesetup-source = Подача:

pagesetup-group-orientation = Орієнтація

pagesetup-portrait = Книжкова

pagesetup-landscape = Альбомна

pagesetup-group-margins = Поля (мм)

pagesetup-left = Ліве:

pagesetup-top = Верхнє:

pagesetup-right = Праве:

pagesetup-bottom = Нижнє:

range-empty = Вкажіть сторінки, наприклад 2-3,9-11.

range-syntax = Номери сторінок і діапазони вводяться через кому, наприклад 2-3,9-11.

range-zero = Нумерація сторінок починається з 1.

range-reversed = У діапазоні перша сторінка більша за останню.

range-past = У документі всього сторінок: { $n }.

# The header of a printed page (written on the paper in the interface language).
print-header-name = Назва осцилограми: "{ $name }"

print-header-times = Початок запису: { $date }, { $time }   Тривалість: { $duration } с

print-header-station = Станція: "{ $station }"   Номер реєстратора: "{ $device }"

print-footer = Звіт сформовано програмою CASTOR

# The printing status window.
pstatus-title = Друк

pstatus-doc = Документ:

pstatus-page = Сторінка:

pstatus-page-of = Стор. { $page } з { $total }

printer-state-paused = Призупинено

printer-state-printing = Друк

printer-state-ready = Готовий

# --- Record dialogs and settings (language work, unit j3) ---

names-title = Кодування назв каналів

names-prompt = Назви каналів запису, можливо, прочитано в неправильному кодуванні. Виберіть кодування, у якому вони читаються правильно:

fileparams-title = Параметри осцилограми

fileparams-channels = Кількість каналів:

fileparams-analog = Кількість аналогових каналів:

fileparams-digital = Кількість дискретних каналів:

fileparams-samples = Кількість вимірювань:

fileparams-line-freq = Частота мережі:

fileparams-station = Станція:

fileparams-device = Номер реєстратора:

fileparams-start = Початок запису:

fileparams-trigger = Момент запуску:

fileparams-time-quality = Якість часу:

fileparams-leap-second = Високосна секунда:

# The clock of a record of COMTRADE 2013: how far its time may be off, $count being 1, 10 or 100 and $unit ns, us, ms or s, and
# whether a second was put in or left out.
time-quality-locked = Годинник синхронізовано

time-quality-error = Годинник не синхронізовано, похибка до { $count } { $unit ->
    [ns] нс
    [us] мкс
    [ms] мс
   *[s] с
 }

time-quality-failed = Годинник несправний, час недостовірний

leap-second-none = Не було

leap-second-added = Додано в цьому записі

leap-second-deleted = Вилучено в цьому записі

leap-second-unknown = Джерело часу про неї не повідомляє

# How much later than its row each channel is sampled: from $least to $most µs (-signed where $least is below 0, -one where they are
# the same), $value where all channels have that; then, after a semicolon, $count channels whose number is too large to be one.
fileparams-skew = Зсув часу каналів:
fileparams-skew-range = { $least }–{ $most } мкс
fileparams-skew-signed = від { $least } до { $most } мкс
fileparams-skew-one = { $most } мкс
fileparams-skew-alike = { $value } мкс у всіх каналах, кутів не змінює
fileparams-skew-left = не враховано: { $count } (понад період мережі)

fileparams-duration = Тривалість:

fileparams-duration-value = { $duration } с

fileparams-sample-rate = Частота дискретизації:

fileparams-encoding = Кодування:

fileparams-correction = Частота для корекції розрахункових значень:

fileparams-no-correction = Не коригувати

# Why the list above is off.
fileparams-correction-rates = Запис має кілька частот дискретизації: для такого запису корекції немає.

settings-title = Налаштування програми

settings-dst-folder = Каталог зберігання файлів опису осцилограм (*.dst):

settings-dst-pick = Каталог зберігання файлів опису осцилограм

settings-group-time = Відображення часу для Comtrade 2013

settings-utc = Відображати в UTC

settings-local = Відображати місцевий час

settings-group-encoding = Відображати згідно з кодуванням:

settings-encoding-note = Увага! Нове кодування застосовується після повторного відкриття файлу осцилограми!

# --- Save, panes (language work, unit j3) ---

# The title of the system's save dialog of «Save as».
dialog-save-record = Зберегти осцилограму як

# Save-as filters.
filter-save-cfg = Осцилограми COMTRADE (*.cfg)

filter-save-cff = Осцилограми COMTRADE'13 (*.cff)

filter-set = Набір параметрів CASTOR (*.set)

status-no-record-save = Немає осцилограми для збереження.

error-unknown-format = { $path } — невідомий формат

prompt-save-changes = Зберегти зміни в { $title }?

# The window of Save As, before the file dialog. The rows of choices: save-standard (1991, 1999, 2013), save-data (ASCII, BINARY, BINARY32, FLOAT32), save-files (save-files-two, save-files-one), save-vectors (btn-one-channel, btn-two-channels).
save-window-title = Зберегти як нову осцилограму
save-standard = Стандарт
save-data = Формат даних
save-files = Файли
save-files-two = .cfg + .dat
save-files-one = один файл .cff
save-vectors = Векторні канали
btn-one-channel = Один канал
btn-two-channels = Два канали
btn-next = Далі…

# While a long record is saved (saving-title) or a choice of the window is looked into (save-checking-title): the titles of the small window with the bar and btn-cancel. error-save-stopped: the save broke off by a fault of the program.
saving-title = Збереження осцилограми
save-checking-title = Перевірка перед збереженням
error-save-stopped = Збереження перервалося через помилку програми

# The tips of a choice that is off.
save-tip-2013 = Є лише в стандарті 2013
save-tip-times = Такий файл не може передати час відліків цієї осцилограми

# Below the rows, for the choice in save-vectors: channels with a magnitude and an angle. $names: some of them, by commas. R, X, P, Q, Re and Im are the ends of the new channels' names, always these letters.
save-one-channel-is = { $names }: у файлі буде крива, а кут даватиме формула з набору параметрів (.set). Без нього та в інших програмах кругова й векторна діаграми правильними не будуть.
save-two-channels-are = { $names }: у файлі будуть дві складові — R і X, P і Q або Re та Im. Кривої самого каналу та заданих на ній рівнів і меж у файлі не буде.

# What the choice cannot keep. $names: channels, by commas; $limit, $ohms: numbers of ohms; $marks: yes, the file marks missing samples; no, it cannot (1991) and has the limit there; $format: BINARY, ASCII.
save-note-ohms =
    { $marks ->
        [no] Опори понад { $limit } Ом ({ $names }) буде записано як { $limit } Ом: у { $format } вони не вміщуються поруч із меншими.
       *[yes] Опори понад { $limit } Ом ({ $names }) буде записано як «немає даних»: у { $format } вони не вміщуються поруч із меншими.
    }
# The same for channels with different limits. $limits: save-note-ohms-limit of each, by commas.
save-note-ohms-each =
    { $marks ->
        [no] Найбільші опори буде записано як межу для каналу: у { $format } вони не вміщуються поруч із меншими. Межі: { $limits }.
       *[yes] Найбільші опори буде записано як «немає даних»: у { $format } вони не вміщуються поруч із меншими. Межі: { $limits }.
    }
save-note-ohms-limit = { $name } — { $limit } Ом
# $marks: no, the file (1991) cannot mark a sample without a value, and the impedance is $limits there; yes, the record is one of 1991 where they stood so, and the new file marks them.
save-note-ohms-stand =
    { $marks ->
        [no] Стандарт 1991 не позначає пропущених даних: на їх місці будуть великі опори ({ $limits }).
       *[yes] Опори, які досі стояли замість пропущених даних ({ $limits }), буде записано як «немає даних».
    }
save-note-ohms-lasting = Серед них і тривале значення близько { $ohms } Ом.
save-note-beforehand = FLOAT32 вибрано тому, що у { $format } найбільші опори не вмістяться поруч із меншими.
# $count: channels; $part: percent of a channel's range.
save-note-rounded = Буде округлено каналів: { $count }. Похибка — до { $part } % розмаху каналу.
save-note-digits = Буде округлено каналів: { $count }. FLOAT32 має 7 значущих цифр.
save-note-counts = Канали у відліках АЦП ({ $names }) матимуть інші відліки: у файлі в них буде нова шкала.
save-note-no-angle = Кут каналів { $names } не збережеться: струми й напруги, з яких їх обчислено, у цьому форматі змінюються надто сильно (округлення або заміна пропущених даних).
save-note-angle-merged = Кут каналів { $names } не збережеться: після об'єднання їхня крива вже не така, яку дає формула.
save-note-missing = Стандарт 1991 не позначає пропущених даних: на їх місці буде попереднє значення.
save-note-ratios = Стандарт 1991 не має коефіцієнтів трансформації: їх у файлі не буде.
save-note-zone = Часовий пояс є лише в стандарті 2013: у файлі його не буде.
# Channels whose names read alike in the code page shown. $names: some of them by commas, each as «the name shown → its name in the file».
save-note-alike = У показаному кодуванні імена деяких каналів збігаються. У файлі такі канали матимуть інші імена: { $names }. У програмі вони показуватимуться як зараз.
save-note-newer = Старіші програми можуть не відкрити такий файл.
save-note-lost = Для { $names } формули вже немає: канали, з яких їх обчислено, видалено. З «Один канал» їхній кут буде втрачено.

# A save of a record that is not the same as its file any more: channels were pasted, merged or deleted. The buttons: menu-save-as, btn-parameters-only, btn-cancel.
prompt-unlike-file =
    Канали { $title } вже не ті, що у файлі осцилограми.
    Набір параметрів (.set) каналів не містить: щоб зберегти їх,
    збережіть нову осцилограму.

# The same question when channels were deleted: with the parameters only, the file keeps them.
prompt-deleted-channels =
    Канали { $title } вже не ті, що у файлі осцилограми.
    Набір параметрів (.set) каналів не містить: щоб зберегти їх
    без видалених, збережіть нову осцилограму.
    Якщо зберегти лише параметри, видалені канали залишаться
    у файлі й з’являться знову, коли його буде відкрито.

# A button of that question: only the parameters are saved.
btn-parameters-only = Лише параметри

# Save As: files the save would replace and the file dialog has not asked about; $name lists them.
prompt-replace-file =
    { $count ->
        [one] Файл { $name } уже існує. Замінити його?
       *[other] Файли { $name } уже існують. Замінити їх?
    }

# The context menu of a docking pane caption.
pane-menu-floating = &Плаваюче

pane-menu-docked = &Закріплене

pane-menu-tabbed = &У вкладці

pane-menu-autohide = &Автоматично ховати

pane-menu-hide = &Сховати

# A row of the properties grid of a diagram.
pane-block-type = Тип блоку

# Captions of the diagram panes.
pane-title-vector = Векторна діаграма

pane-title-circle = Кругова діаграма

pane-title-differential = Диференційна діаграма

pane-title-frequency = Частотна діаграма

pane-tip-close = Закрити

pane-tip-dock = Закріпити

pane-tip-autohide = Автоматично ховати

# --- Vector diagram header (unit j3) ---

# Label of the vector diagram header box, voltage row.
diag-header-umax = U макс

diag-header-imax = I макс

# Group scale of the vector diagram header; the unit follows the language.
diag-header-volts = { $value } В

diag-header-amps = { $value } А


# Quick analysis (the property sheet with seven pages). Page titles in the Outlook bar on the left.
quick-title = Швидкий аналіз
quick-calc = Розрахувати
quick-cancel = Скасувати
quick-page-symmetric = Симетричні складові
quick-page-zero = Нульова послідовність
quick-page-phase-phase = Міжфазні опори
quick-page-phase = Фазні опори
quick-page-differential = Диференційні струми
quick-page-formula = Редактор формул

# The page of the «Quick analysis» sheet that adds a time axis among the channels (its title in the bar), and its fields.
quick-page-time-axis = Вісь часу
axis-page-title = Додаткова вісь часу
# The name a new axis gets, shown at the left of its row.
axis-default-name = Вісь часу
axis-name = Назва
axis-unit = Одиниці
# The moment an added time axis counts from: the field on the page and the submenu of the axis' menu.
axis-zero = Нуль осі
axis-zero-start = Початок запису
axis-zero-trigger = Момент пуску
axis-zero-v1 = Вертикальний візир 1
axis-zero-v2 = Вертикальний візир 2
axis-zero-v3 = Вертикальний візир 3
# Where the new axis goes.
axis-place = Розташування
axis-place-below = Під вибраним каналом
axis-place-end = У кінці
# The button that adds the axis.
axis-add = Додати
# The menu of an added time axis and the dialog that renames it.
axis-rename = Перейменувати…
axis-rename-title = Назва осі часу
axis-delete = Видалити
# The short caption on the page's icon (differential current).
quick-glyph-differential = Iдиф
quick-currents = Струми
quick-voltages = Напруги
quick-calc-ib = Розрахувати Ib за Ia та Ic *
quick-itr = Iтр, А:
quick-itr-note = - струм точної роботи
quick-isolated-note = * - лише в мережах з ізольованою нейтраллю
quick-phase-voltages = Фазні напруги
quick-line-voltages = Лінійні напруги
quick-off = Відключити
quick-zero-i-group = Струм 3Io
quick-zero-u-group = Напруга 3Uo
quick-calculated = Розрахований
quick-measured = Виміряний
quick-measured-voltage = Виміряна
quick-u0-from-phase = Розрахована з Ua, Ub, Uc
quick-u0-from-delta = Розрахована з Uни, Uик
quick-uni = Uни:
quick-uik = Uик:
quick-phase-i0-group = Струм 3Io*
quick-comp-title = Розрахунок коефіцієнта компенсації струму 3Io
quick-per-unit = За питомими параметрами
quick-per-coeff = За коефіцієнтами компенсації
quick-x1 = X1, Ом/км:
quick-r1 = R1, Ом/км:
quick-x0 = X0, Ом/км:
quick-r0 = R0, Ом/км:
quick-xm = Xm, Ом/км:
quick-rm = Rm, Ом/км:
quick-f0 = Ф0, град:
quick-fm = Фm, град:
quick-i0-note = * Струм нульової послідовності розраховується з фазних струмів
quick-parallel-group = Струм 3Io паралельної лінії
quick-arms-count = Кількість плечей:
quick-phases-count = Кількість фаз:
quick-reduction-group = Приведення плечей
quick-by-power = За потужністю
quick-by-rated-current = За номінальним струмом
quick-by-reduction-ratio = За коефіцієнтом приведення
quick-by-ct-ratio = За коефіцієнтом трансформації ТС
quick-conn-group = Врахування групи з'єднань
quick-conn-none = Не враховувати
quick-conn-sequences = За послідовностями
quick-conn-delta = Цифровий трикутник
quick-current-arm = Поточне плече:
quick-arm = Плече { $n }
quick-by-power-colon = За потужністю:
quick-by-rated-current-colon = За номінальним струмом:
quick-by-reduction-ratio-colon = За коефіцієнтом приведення:
quick-by-ct-ratio-colon = За коефіцієнтом трансформації ТС:
quick-k-reduction = Kпр:
quick-k-ct = Kтс:
quick-k-ct-base = Kтс.баз:
quick-s-rated = Sном, кВА:
quick-u-rated = Uном, кВ:
quick-i-rated = Iном, А:
quick-group-colon = Група:
quick-remove-i0 = Видалити I0
quick-restraint-group = Розрахунок гальмівного струму
quick-restraint-sum = Півсума модулів струмів
quick-restraint-diff = Піврізниця струмів
quick-restraint-max = Максимальний зі струмів
quick-k-restraint = Kгальм:

# The formula editor (the last page) and the dialog that adds a formula.
formula-col-name = Назва каналу
formula-col-formula = Формула
formula-load = Завантажити
formula-save = Зберегти
formula-add = Додати
formula-delete = Видалити
formula-delete-all = Видалити все
formula-filter-frm = Обчислювані канали CASTOR (*.frm)
formula-filter-all = Усі файли (*.*)
formula-add-title = Додати нову формулу
formula-name-label = Назва каналу:
formula-formula-label = Формула:
formula-load-first = Спочатку завантажте осцилограму.

# The oscillogram finder.
finder-title = Пошук файлів
finder-choose-folder = Виберіть папку для пошуку
finder-select = Вибрати
finder-recursive = З підпапками
finder-folder = Папка:
finder-station = Станція:
finder-block = Блок:
finder-from = З:
finder-to = До:
finder-all = Усі
finder-col-name = Назва файлу
finder-col-station = Станція
finder-col-block = Блок
finder-col-date = Дата
finder-col-time = Час
finder-searching = Пошук файлів...
finder-delete = Видалити файли
finder-open = Відкрити файли
finder-close = Закрити
finder-yes = Так
finder-no = Ні
finder-confirm-permanent = Видалити назавжди файли ({ $count })?
finder-confirm-trash = Перемістити файли в кошик ({ $count })?
finder-desktop = Робочий стіл
finder-computer = Комп'ютер
# A long date as the date pickers show it: the day, the month in the genitive, the year.
finder-long-date = { $d } { $month } { $y } р.
finder-month-gen-1 = січня
finder-month-gen-2 = лютого
finder-month-gen-3 = березня
finder-month-gen-4 = квітня
finder-month-gen-5 = травня
finder-month-gen-6 = червня
finder-month-gen-7 = липня
finder-month-gen-8 = серпня
finder-month-gen-9 = вересня
finder-month-gen-10 = жовтня
finder-month-gen-11 = листопада
finder-month-gen-12 = грудня
# The calendar's header: the month by itself, then the year.
finder-month-1 = Січень
finder-month-2 = Лютий
finder-month-3 = Березень
finder-month-4 = Квітень
finder-month-5 = Травень
finder-month-6 = Червень
finder-month-7 = Липень
finder-month-8 = Серпень
finder-month-9 = Вересень
finder-month-10 = Жовтень
finder-month-11 = Листопад
finder-month-12 = Грудень
# The calendar's weekday heads, Monday first.
finder-weekday-1 = Пн
finder-weekday-2 = Вт
finder-weekday-3 = Ср
finder-weekday-4 = Чт
finder-weekday-5 = Пт
finder-weekday-6 = Сб
finder-weekday-7 = Нд

# The formula dialog: the template tree (design 6, #348).
ftree-formula = Формула
ftree-signals = Аналіз сигналів
ftree-angle = Кут
ftree-cos-angle = Cos кута між Uф та Iф
ftree-angle-between = Кут між сигналами
ftree-rms = Середньоквадратичне значення
ftree-harmonic-rms = Діюче значення гармоніки
ftree-dc = Стала складова
ftree-fault-component = Аварійна складова
ftree-frequencies = Частоти
ftree-currents = Струми
ftree-current-ib = Струм Ib
ftree-current-3io = Струм 3Io
ftree-current-i1 = Струм I1
ftree-current-i2 = Струм I2
ftree-voltages = Напруги
ftree-line-voltages = Лінійні напруги
ftree-from-phase = За фазними напругами
ftree-from-line = За лінійними напругами
ftree-phase-voltages = Фазні напруги
ftree-ua = Ua
ftree-ub = Ub
ftree-uc = Uc
ftree-sequence = Симетричні складові
ftree-voltage-3uo = Напруга 3Uo
ftree-voltage-u1 = Напруга U1
ftree-voltage-u2 = Напруга U2
ftree-voltage-circuit-fault = U несправності кіл напруги
ftree-power = Потужності
ftree-power-factor = Коефіцієнт потужності
ftree-per-phase = Фазна
ftree-three-phase = Трифазного кола
ftree-three-wattmeter = Метод трьох ватметрів
ftree-two-wattmeter = Метод двох ватметрів
ftree-active-p = Активна P
ftree-reactive-q = Реактивна Q
ftree-apparent-s = Повна S
ftree-impedances = Опори
ftree-phase-phase = Фаза-фаза
ftree-resistance-r = Активний R
ftree-reactance-x = Реактивний X
ftree-impedance-z = Повний Z
ftree-phase-ground = Фаза-земля
ftree-by-unit-parameters = За питомими параметрами
ftree-by-compensation = За коефіцієнтами компенсації
ftree-differential = Диференційний захист
ftree-arm-scaling = Приведення плечей
ftree-by-scaling-factor = За коефіцієнтом приведення
ftree-by-ct-ratio = За коефіцієнтом трансформації ТС
ftree-by-power = За потужністю
ftree-by-rated-current = За номінальним струмом
ftree-vector-group = Врахування групи з'єднань
ftree-by-sequences = За послідовностями
ftree-digital-delta = Цифровий трикутник
ftree-channel-ia = Канал Ia
ftree-channel-ib = Канал Ib
ftree-channel-ic = Канал Ic
ftree-differential-current = Диференційний струм
ftree-sum-of-currents = Сума струмів
ftree-restraint-current = Гальмівний струм
ftree-sum-of-magnitudes = Сума модулів струмів
ftree-difference = Різниця струмів
ftree-maximum = Максимальний зі струмів

# The formula dialog: the labels of the fields.
ffield-channel = Канал:
ffield-if1 = Iф1:
ffield-if2 = Iф2:
ffield-uf23 = Uф2-ф3:
ffield-uf12 = Uф1-ф2:
ffield-itr = Iтр:
ffield-uf = Uф:
ffield-if = Iф:
ffield-phi0 = Ф0:
ffield-phim = Фm:
ffield-ktr-ul = KтрUл:
ffield-ktr-3uo = Kтр3Uo:
ffield-group = Група:
ffield-drop-zero-sequence = Видаляти нульову послідовність
ffield-krestraint = Kгальм:
ffield-formula = Формула:
ffield-uphase1 = U фазн.1:
ffield-uphase2 = U фазн.2:
ffield-uline1 = U лін.1:
ffield-uline2 = U лін.2:
ffield-harmonic = Гармоніка:
ffield-channel1 = Канал 1:
ffield-channel2 = Канал 2:
ffield-power-channel = Потужність:
ffield-kscale = Kприв:
ffield-kct = Kтс:
ffield-kct-base = Kтсбаз:
ffield-srated = Sном:
ffield-urated = Uном:
ffield-irated = Iном:
ffield-uref-phase = Uоп.фаза:
ffield-uf1 = Uф1:
ffield-uf2 = Uф2:
ffield-uni = Uни:
ffield-unk = Uнк:

# The formula dialog: messages and the entries of a channel list that are not channels.
formula-msg-bad-name = Неправильне ім'я каналу.
formula-msg-name-taken = Таке ім'я каналу вже існує.
formula-msg-name-in-file = Таке ім'я має у файлі осцилограми інший її канал: перейменований, видалений або в іншому кодуванні.
formula-msg-name-alike = Назва відрізняється від «{ $name }» лише великими й малими літерами, а формули їх не розрізняють.
formula-no-params = Параметри відсутні
formula-not-counted = Не враховувати
formula-not-used = Не викор.
formula-no-channel = Канал відсутній
# The base of the name proposed for a new formula channel (a number follows).
formula-default-name = Канал

# Units as the interface shows them (design 6.3). The record's canonical unit stays Latin; these are the texts after the SI prefix.
unit-a = А
unit-v = В
unit-va = ВА
unit-w = Вт
unit-var = вар
unit-var-cap = ВАр
unit-ohm = Ом
unit-f = Ф
unit-h = Гн
unit-hz = Гц
unit-siemens = См
unit-deg = °
unit-nom = ном
unit-pu = в.о.
unit-per-second = /с
# The SI prefixes of a displayed value.
prefix-nano = н
prefix-micro = мк
prefix-milli = м
prefix-kilo = к
prefix-mega = М
prefix-giga = Г
prefix-tera = Т
prefix-peta = П
# The result of synchronising two records (the merge bar's status; the first one is also a message box).
sync-done = Синхронізацію виконано успішно
sync-no-overlap = Осцилограми не перетинаються за часом
sync-cursor-before-3-periods = Червоний візор має бути не ближче ніж за 3 періоди від початку осцилограми
sync-cursor-before-1-5-periods = Червоний візор має бути не ближче ніж за 1.5 періоду від початку осцилограми
sync-cursor-outside = Візор вийшов за межі осцилограми
sync-no-transition = Встановіть візор на ділянку переходу від нормального режиму до аварійного
sync-unstable = Нестаціонарна ділянка. Встановіть червоний візор на ділянку нормального режиму
sync-missing-samples = Біля візора в каналах пропущено відліки. Встановіть червоний візор на ділянку без пропусків

# Formula errors (the message box of a formula that cannot be evaluated). { $formula } is the formula's text; in the
# "not defined" message { $owner } is the definition's name and { $ident } the name its formula may not use.
formula-message-syntax = { $formula }: Синтаксична помилка у формулі
formula-message-variable = { $formula }: Змінну не знайдено
formula-message-arg-count = Неправильна кількість змінних: '{ $formula }'
formula-message-needs-channel = Аргумент функції має бути каналом: '{ $formula }'
formula-message-bad-channel-name = Ім'я каналу задано неправильно.
formula-message-not-defined = { $owner }: '{ $ident }' -  не визначено
formula-message-invalid-result = { $formula }: Результат недійсний

# The record's time stamp in the parameters bar: the mark after a local time (UTC times say "(UTC)").
record-local-time = Місцевий час
# File errors.
error-bad-file-format = Неправильний формат файлу
error-cff-revision = У форматі .cff можна зберігати лише осцилограми стандарту COMTRADE'13 і новіші
error-missing-file = Не знайдено файл { $path }
error-file-read = Не вдалося прочитати файл { $path }: { $error }
error-cfg-ends = Файл .cfg обривається (рядок { $line })
error-cfg-analog-count = У файлі .cfg не читається кількість аналогових каналів (рядок { $line })
error-bad-dat = Не вдалося прочитати дані файлу .dat
# Save As: $error is the reason in a few words. The program adds the file to the line.
error-new-record-unread = Файли нової осцилограми записано, але прочитати її не вдалося ({ $error }). У вкладці лишилася попередня осцилограма.
# Save As onto a file that is open in another tab, which is refused; the file dialog opens again. $file is the file, $tab the title of the tab.
error-save-onto-open-file = Файл { $file } відкрито в іншій вкладці («{ $tab }»). Виберіть іншу назву або спершу закрийте ту вкладку.
# A failed save. The first line is $error, the system's reason, and the program adds the file to that line; then: the file $name could not be given its old contents back, which are in the file $kept beside it.
error-old-file-kept =
    { $error }
    Файл { $name } не вдалося повернути. Його попередні відліки збережено поруч, у файлі { $kept }.

# The comment the program writes into a merged record (text written into the record, in the language at the moment of merging).
# Each line is one message: { $n } is the record's number in the merge (1, 2), { $value } the line's value.
merge-header-title = CASTOR, Об'єднана осцилограма
merge-header-sources-line = Вихідні осцилограми:
merge-header-record-line = { $n }) Осцилограма { $n }
merge-header-name-line = Ім'я осцилограми: { $value }
merge-header-station-line = Станція:{ $value }
merge-header-block-line = Номер реєстратора: { $value }
merge-header-start-line = Початок запису: { $value }
merge-header-comment-line = Коментар:

# The channel names the program generates for the differential current (written into the record): { $phase } is the
# phase letter (a, b, c), { $arm } the arm's number (1, 2, …).
quick-channel-reduced = I{ $phase } плече { $arm } прив.
quick-channel-turned = I{ $phase } плече { $arm } прив. пов.
quick-channel-diff = I{ $phase } диф.
quick-channel-restraint = I{ $phase } гальм.
