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
# The unit after every label of the time ruler.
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

# Quick analysis (the property sheet with six pages). Page titles in the Outlook bar on the left.
quick-title = Quick analysis
quick-calc = Calculate
quick-cancel = Cancel
quick-page-symmetric = Symmetrical components
quick-page-zero = Zero sequence
quick-page-phase-phase = Phase-to-phase impedances
quick-page-phase = Phase impedances
quick-page-differential = Differential currents
quick-page-formula = Formula editor
# The short caption on the page's icon (differential current).
quick-glyph-differential = Idiff
quick-currents = Currents
quick-voltages = Voltages
quick-calc-ib = Calculate Ib from Ia and Ic *
quick-itr = Iop, A:
quick-itr-note = - accurate operation current
quick-isolated-note = * - only in isolated-neutral networks
quick-phase-voltages = Phase voltages
quick-line-voltages = Line voltages
quick-off = Disable
quick-zero-i-group = Current 3Io
quick-zero-u-group = Voltage 3Uo
quick-calculated = Calculated
quick-measured = Measured
quick-u0-from-phase = Calculated from Ua, Ub, Uc
quick-u0-from-delta = Calculated from Uni, Uik
quick-uni = Uni:
quick-uik = Uik:
quick-phase-i0-group = Current 3Io*
quick-comp-title = Calculation of the 3Io compensation factor
quick-per-unit = By per-unit-length parameters
quick-per-coeff = By compensation factors
quick-x1 = X1, Ohm/km:
quick-r1 = R1, Ohm/km:
quick-x0 = X0, Ohm/km:
quick-r0 = R0, Ohm/km:
quick-xm = Xm, Ohm/km:
quick-rm = Rm, Ohm/km:
quick-f0 = φ0, deg:
quick-fm = φm, deg:
quick-i0-note = * The zero-sequence current is calculated from the phase currents
quick-parallel-group = Current 3Io of the parallel line
quick-arms-count = Number of arms:
quick-phases-count = Number of phases:
quick-reduction-group = Arm reduction
quick-by-power = By power
quick-by-rated-current = By rated current
quick-by-reduction-ratio = By reduction ratio
quick-by-ct-ratio = By CT transformation ratio
quick-conn-group = Connection group compensation
quick-conn-none = Not counted
quick-conn-sequences = By sequences
quick-conn-delta = Digital delta
quick-current-arm = Current arm:
quick-arm = Arm { $n }
quick-by-power-colon = By power:
quick-by-rated-current-colon = By rated current:
quick-by-reduction-ratio-colon = By reduction ratio:
quick-by-ct-ratio-colon = By CT transformation ratio:
quick-k-reduction = Kred:
quick-k-ct = Kct:
quick-k-ct-base = Kct.base:
quick-s-rated = Srated, kVA:
quick-u-rated = Urated, kV:
quick-i-rated = Irated, A:
quick-group-colon = Group:
quick-remove-i0 = Remove I0
quick-restraint-group = Restraint current calculation
quick-restraint-sum = Half-sum of current magnitudes
quick-restraint-diff = Half-difference of currents
quick-restraint-max = Maximum of the currents
quick-k-restraint = Krest:

# The formula editor (the last page) and the dialog that adds a formula.
formula-col-name = Channel name
formula-col-formula = Formula
formula-load = Load
formula-save = Save
formula-add = Add
formula-delete = Delete
formula-delete-all = Delete all
formula-filter-frm = CASTOR computed channels (*.frm)
formula-filter-all = All files (*.*)
formula-add-title = Add a new formula
formula-name-label = Channel name:
formula-formula-label = Formula:
formula-load-first = Load a record first.

# The oscillogram finder.
finder-title = File search
finder-choose-folder = Choose a folder to search
finder-select = Select
finder-recursive = Subfolders too
finder-folder = Folder:
finder-station = Station:
finder-block = Device:
finder-from = From
finder-to = To
finder-all = All
finder-col-name = File name
finder-col-station = Station
finder-col-block = Device
finder-col-date = Date
finder-col-time = Time
finder-searching = Searching for files...
finder-delete = Delete files
finder-open = Open files
finder-close = Close
finder-yes = Yes
finder-no = No
finder-confirm-permanent = Permanently delete the files ({ $count })?
finder-confirm-trash = Move the files to the recycle bin ({ $count })?
finder-desktop = Desktop
finder-computer = Computer
# A long date as the date pickers show it: the month, the day, the year.
finder-long-date = { $month } { $d }, { $y }
finder-month-gen-1 = January
finder-month-gen-2 = February
finder-month-gen-3 = March
finder-month-gen-4 = April
finder-month-gen-5 = May
finder-month-gen-6 = June
finder-month-gen-7 = July
finder-month-gen-8 = August
finder-month-gen-9 = September
finder-month-gen-10 = October
finder-month-gen-11 = November
finder-month-gen-12 = December
# The calendar's header: the month by itself, then the year.
finder-month-1 = January
finder-month-2 = February
finder-month-3 = March
finder-month-4 = April
finder-month-5 = May
finder-month-6 = June
finder-month-7 = July
finder-month-8 = August
finder-month-9 = September
finder-month-10 = October
finder-month-11 = November
finder-month-12 = December
# The calendar's weekday heads, Monday first.
finder-weekday-1 = Mon
finder-weekday-2 = Tue
finder-weekday-3 = Wed
finder-weekday-4 = Thu
finder-weekday-5 = Fri
finder-weekday-6 = Sat
finder-weekday-7 = Sun

# The formula dialog: the template tree (design 6, #348).
ftree-formula = Formula
ftree-signals = Signal analysis
ftree-angle = Angle
ftree-cos-angle = Cos of the angle between Uph and Iph
ftree-angle-between = Angle between signals
ftree-rms = Root mean square value
ftree-harmonic-rms = RMS value of a harmonic
ftree-dc = DC component
ftree-fault-component = Fault component
ftree-frequencies = Frequencies
ftree-currents = Currents
ftree-current-ib = Current Ib
ftree-current-3io = Current 3Io
ftree-current-i1 = Current I1
ftree-current-i2 = Current I2
ftree-voltages = Voltages
ftree-line-voltages = Line voltages
ftree-from-phase = From phase voltages
ftree-from-line = From line voltages
ftree-phase-voltages = Phase voltages
ftree-ua = Ua
ftree-ub = Ub
ftree-uc = Uc
ftree-sequence = Symmetrical components
ftree-voltage-3uo = Voltage 3Uo
ftree-voltage-u1 = Voltage U1
ftree-voltage-u2 = Voltage U2
ftree-voltage-circuit-fault = Voltage-circuit fault U
ftree-power = Power
ftree-power-factor = Power factor
ftree-per-phase = Per phase
ftree-three-phase = Three-phase circuit
ftree-three-wattmeter = Three-wattmeter method
ftree-two-wattmeter = Two-wattmeter method
ftree-active-p = Active P
ftree-reactive-q = Reactive Q
ftree-apparent-s = Apparent S
ftree-impedances = Impedances
ftree-phase-phase = Phase-to-phase
ftree-resistance-r = Resistance R
ftree-reactance-x = Reactance X
ftree-impedance-z = Impedance Z
ftree-phase-ground = Phase-to-ground
ftree-by-unit-parameters = By per-length parameters
ftree-by-compensation = By compensation factors
ftree-differential = Differential protection
ftree-arm-scaling = Arm scaling
ftree-by-scaling-factor = By scaling factor
ftree-by-ct-ratio = By CT ratio
ftree-by-power = By power
ftree-by-rated-current = By rated current
ftree-vector-group = Vector group compensation
ftree-by-sequences = By sequence components
ftree-digital-delta = Digital delta
ftree-channel-ia = Channel Ia
ftree-channel-ib = Channel Ib
ftree-channel-ic = Channel Ic
ftree-differential-current = Differential current
ftree-sum-of-currents = Sum of currents
ftree-restraint-current = Restraint current
ftree-sum-of-magnitudes = Sum of current magnitudes
ftree-difference = Difference of currents
ftree-maximum = Maximum of currents

# The formula dialog: the labels of the fields.
ffield-channel = Channel:
ffield-if1 = Iph1:
ffield-if2 = Iph2:
ffield-uf23 = Uph2-ph3:
ffield-uf12 = Uph1-ph2:
ffield-itr = Itr:
ffield-uf = Uph:
ffield-if = Iph:
ffield-phi0 = Phi0:
ffield-phim = Phim:
ffield-ktr-ul = KtrUl:
ffield-ktr-3uo = Ktr3Uo:
ffield-group = Group:
ffield-drop-zero-sequence = Remove the zero sequence
ffield-krestraint = Krest:
ffield-formula = Formula:
ffield-uphase1 = Uph 1:
ffield-uphase2 = Uph 2:
ffield-uline1 = Uline 1:
ffield-uline2 = Uline 2:
ffield-harmonic = Harmonic:
ffield-channel1 = Channel 1:
ffield-channel2 = Channel 2:
ffield-power-channel = Power channel:
ffield-kscale = Kscale:
ffield-kct = Kct:
ffield-kct-base = Kctbase:
ffield-srated = Srated:
ffield-urated = Urated:
ffield-irated = Irated:
ffield-uref-phase = Uref ph:
ffield-uf1 = Uph1:
ffield-uf2 = Uph2:
ffield-uni = Uni:
ffield-unk = Unk:

# The formula dialog: messages and the entries of a channel list that are not channels.
formula-msg-bad-name = Invalid channel name.
formula-msg-name-taken = A channel with this name already exists.
formula-no-params = There are no parameters
formula-not-counted = Not counted
formula-not-used = Not used
formula-no-channel = No channel
# The base of the name proposed for a new formula channel (a number follows).
formula-default-name = Channel
