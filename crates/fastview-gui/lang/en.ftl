# English (shipped; the fallback of every other language).
language-name = English

ribbon-group-file = File
ribbon-group-diagrams = Diagrams
ribbon-group-view = Oscillogram view
ribbon-group-editing = Editing
ribbon-group-analysis = Protection

# The tooltip of the Protection analysis button (the button label above is short to fit).
tooltip-group-analysis = Relay-protection analysis

tooltip-coming-later = Coming in a later version

channels-selected =
    { $count ->
        [one] { $count } channel selected
       *[other] { $count } channels selected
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
lane-toggle-dc-tip = Remove the DC component of this channel
lane-toggle-invert-tip = Invert this channel
lane-toggle-rms-tip = RMS value of this channel
# The unit after the first label of the time ruler.
unit-us = µs
unit-ms = ms
unit-s = s
# The badges of the vertical visors 1-3 and the horizontal visors 1-2.
visor-v1 = V1
visor-v2 = V2
visor-v3 = V3
visor-h1 = HV1
visor-h2 = HV2

# The status bar (design 3.5). A field per shown visor; the label ends with a colon, the value follows in monospace.
status-v-visor = Vert. visor { $n }:
status-v-interval = Vert. interval:
status-h-visor = Hor. visor { $n }:
status-h-interval = Hor. interval:

# The rows of the status bar's right-click menu (what the field is called without its colon).
status-menu-v-visor = Vert. visor { $n }
status-menu-v-interval = Vert. interval
status-menu-h-visor = Hor. visor { $n }
status-menu-h-interval = Hor. interval
status-config-title = Status bar

# The time units after a vertical visor's value.
status-unit-us = µs
status-unit-ms = ms
status-unit-s = s

# The message at the right end of the status bar when nothing else is said.
status-ready = Ready

# The tooltip of the close button on the active record tab.
tab-close = Close
