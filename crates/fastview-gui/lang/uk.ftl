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
ftree-maximum = Максимальний із струмів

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
ffield-power-channel = Канал потужності:
ffield-kscale = Kприв:
ffield-kct = Kтс:
ffield-kct-base = Kтсбаз:
ffield-srated = Sном:
ffield-urated = Uном:
ffield-irated = Iном:
ffield-uref-phase = Uоп.фаза:
ffield-uf1 = Uф1:
ffield-uf2 = Uф2:
ffield-uni = Uні:
ffield-unk = Uнк:

# The formula dialog: messages and the entries of a channel list that are not channels.
formula-msg-bad-name = Неправильне ім'я каналу.
formula-msg-name-taken = Таке ім'я каналу вже існує.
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
# The RMS item of a grouped channel's one-line statistics.
group-stat-rms = СКЗ:

# The result of synchronising two records (the merge bar's status; the first one is also a message box).
sync-done = Синхронізацію виконано успішно
sync-no-overlap = Осцилограми не перетинаються за часом
sync-cursor-before-3-periods = Червоний візор має відстояти від початку осцилограми більш ніж на 3 періоди
sync-cursor-before-1-5-periods = Червоний візор має відстояти від початку осцилограми більш ніж на 1.5 періоду
sync-cursor-outside = Візор вийшов за межі осцилограми
sync-no-transition = Встановіть візор на ділянку переходу від нормального режиму до аварійного
sync-unstable = Нестаціонарна ділянка. Встановіть червоний візор на ділянку нормального режиму

# Formula errors (the message box of a formula that cannot be evaluated).
formula-error-syntax = Синтаксична помилка у формулі
formula-error-variable = Змінну не знайдено
formula-error-arg-count = Неправильна кількість змінних
formula-error-needs-channel = Аргумент функції має бути каналом
formula-error-bad-channel-name = Ім'я каналу задано неправильно.
formula-error-not-defined = не визначено
formula-error-invalid-result = Результат недійсний

# The record's time stamp in the parameters bar: the mark after a local time (UTC times say "(UTC)").
record-local-time = Місцевий час
# File errors.
error-bad-file-format = Неправильний формат файлу
error-cff-revision = У форматі .cff можна зберігати лише осцилограми стандарту COMTRADE'13 і новіші

# The comment the program writes into a merged record (text written into the record, in the language at the moment of merging).
merge-header-title = CASTOR, Об'єднана осцилограма
merge-header-sources = Вихідні осцилограми
merge-header-record = Осцилограма
merge-header-name = Ім'я осцилограми
merge-header-station = Станція
merge-header-block = Номер реєстратора
merge-header-start = Початок запису
merge-header-comment = Коментар

# The words of the channel names the program generates for the differential current (written into the record).
quick-name-arm = плече
quick-name-reduced = прив.
quick-name-turned = пов.
quick-name-diff = диф.
quick-name-restraint = гальм.
