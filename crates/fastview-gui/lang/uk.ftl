# Українська (shipped).
language-name = Українська

ribbon-group-file = Файл
ribbon-group-diagrams = Діаграми
ribbon-group-view = Вигляд осцилограми
ribbon-group-editing = Редагування
ribbon-group-analysis = Аналіз РЗА

tooltip-group-analysis = Аналіз релейного захисту та автоматики

tooltip-coming-later = З'явиться в наступних версіях

channels-selected =
    { $count ->
        [one] Вибрано { $count } канал
        [few] Вибрано { $count } канали
       *[other] Вибрано { $count } каналів
    }

# The channel area: a lane's header, the time ruler and the visor badges.
# The stat rows under a channel's name (kept short: the row is 20 high).
lane-toggle-dc = -DC
lane-toggle-invert = -1
lane-toggle-rms = RMS
lane-chip-zoom = ↕
lane-chip-ratio = K
lane-chip-h1 = H1
lane-chip-adc = #
lane-stat-rms = RMS:
lane-stat-h1 = H1:
lane-stat-min = Min:
lane-stat-max = Max:
lane-toggle-dc-tip = Прибрати постійну складову цього каналу
lane-toggle-invert-tip = Інвертувати цей канал
lane-toggle-rms-tip = Діюче значення (RMS) цього каналу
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

# The tooltip of the close button on the active record tab.
tab-close = Закрити

# Quick analysis (the property sheet with six pages). Page titles in the Outlook bar on the left.
quick-title = Швидкий аналіз
quick-calc = Розрахувати
quick-cancel = Скасувати
quick-page-symmetric = Симетричні складові
quick-page-zero = Нульова послідовність
quick-page-phase-phase = Міжфазні опори
quick-page-phase = Фазні опори
quick-page-differential = Диференційні струми
quick-page-formula = Редактор формул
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
quick-u0-from-phase = Розрахована з Ua, Ub, Uc
quick-u0-from-delta = Розрахована з Uні, Uік
quick-uni = Uні:
quick-uik = Uік:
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
# The name proposed for a new computed channel; the number makes it unique.
formula-default-name = Канал{ $n }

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
