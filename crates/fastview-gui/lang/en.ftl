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

# Units as the interface shows them (design 6.3). The record's canonical unit stays Latin; these are the texts after the SI prefix.
unit-a = A
unit-v = V
unit-va = VA
unit-w = W
unit-var = var
unit-var-cap = VAr
unit-ohm = Ω
unit-f = F
unit-h = H
unit-hz = Hz
unit-siemens = S
unit-deg = °
unit-nom = nom
unit-pu = p.u.
unit-per-second = /s
# The SI prefixes of a displayed value.
prefix-nano = n
prefix-micro = µ
prefix-milli = m
prefix-kilo = k
prefix-mega = M
prefix-giga = G
prefix-tera = T
prefix-peta = P
# The RMS item of a grouped channel's one-line statistics.
group-stat-rms = RMS:
