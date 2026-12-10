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
# The unit after the first label of the time ruler.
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
