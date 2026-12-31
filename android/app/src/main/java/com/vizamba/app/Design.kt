package com.vizamba.app

import androidx.compose.ui.semantics.role
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.zIndex
import kotlinx.coroutines.launch
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.composed
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.border
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.animation.core.animateFloat
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.toArgb
import androidx.compose.runtime.remember
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.geometry.Size
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.indication
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.animation.Crossfade
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.ui.Alignment
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

object Se {
    val Base: Color get() = Themes.now.base
    val Raised: Color get() = Themes.now.raised
    val Lifted: Color get() = Themes.now.lifted
    val Overlay: Color get() = Themes.now.overlay
    val Hover: Color get() = Themes.now.hover
    val Field: Color get() = Themes.now.field
    /** The lighter band that sweeps across a block that is still loading. */
    val Sheen: Color get() = Themes.now.sheen
    val Line: Color get() = Themes.now.line
    val Strong: Color get() = Themes.now.strong
    val Track: Color get() = Themes.now.track
    val Primary: Color get() = Themes.now.primary
    val Secondary: Color get() = Themes.now.secondary
    val Muted: Color get() = Themes.now.muted
    val Disabled: Color get() = Themes.now.disabled
    val accent = androidx.compose.runtime.mutableStateOf(Color(0xFFFF7A1A))
    val Accent: Color get() = accent.value

    val xxs = 4.dp
    val xs = 8.dp
    val s = 12.dp
    val m = 16.dp
    val l = 24.dp
    val xl = 32.dp
    val xxl = 48.dp

    /** The smallest touch target (the desktop's 32 px becomes 48 dp on a phone). */
    val Target = 48.dp
    val Soft: RoundedCornerShape get() = RoundedCornerShape(Themes.now.soft)

    /** The icons, in the one weight they have: named for bold too, so Android's bold text does not thicken them (unevenly) itself. */
    val Phosphor = FontFamily(Font(R.font.phosphor, FontWeight.Normal), Font(R.font.phosphor, FontWeight.Bold))
    private val BodyFace: FontFamily get() = Themes.now.body.family
    private val TitleFace: FontFamily get() = Themes.now.title.family

    val Caption: TextStyle get() = TextStyle(fontFamily = BodyFace, fontSize = 11.sp, color = Secondary)
    /** A caption whose digits are all as wide (fonts that have them), for a time that counts: it stays still while it runs. */
    val Clock: TextStyle get() = Caption.copy(fontFeatureSettings = "tnum")
    val Body: TextStyle get() = TextStyle(fontFamily = BodyFace, fontSize = 14.sp, color = Primary)
    val Subtitle: TextStyle get() = TextStyle(fontFamily = BodyFace, fontSize = 18.sp, color = Primary, fontWeight = FontWeight.Bold)
    val Title: TextStyle get() = TextStyle(fontFamily = TitleFace, fontSize = 22.sp, color = Primary, fontWeight = FontWeight.Bold)
    val LyricsLine = 36.sp
    /** The same for lyrics in a place under three such lines high (the player beside the page on a phone on its side), in `Subtitle`. */
    val LyricsLineSmall = 24.sp
    /** The line being sung under the full player's cover, in `Title`. */
    val LyricsLineUnder = 28.sp
    val Display: TextStyle get() = TextStyle(fontFamily = TitleFace, fontSize = 28.sp, color = Primary, fontWeight = FontWeight.Bold)
    /** Upper-case tracked labels (section titles, words buttons): one style. */
    val Label: TextStyle get() = TextStyle(fontFamily = BodyFace, fontSize = 11.sp, color = Secondary, fontWeight = FontWeight.Bold, letterSpacing = 1.4.sp)
    val ButtonText: TextStyle get() = Label.copy(fontWeight = if (Themes.now.body == Face.Inter) FontWeight.Medium else FontWeight.Bold, fontFeatureSettings = "tnum")

    object Tint {
        /** The share of its width a picture beside the player's words fades out over (a phone on its side). */
        const val BackdropSideFade = 0.30f
        const val HeaderRise = 0.22f
        const val Current = 0.08f
        /** The dots of a cover still loading: how light one is at rest, and at the middle of the wave. */
        const val DotRest = 0.04f
        const val DotLit = 0.32f
        /** The ground under the LOCAL tag. */
        const val Tag = 0.8f
        const val Hover = 0.12f
        const val On = 0.16f
        const val Drop = 0.18f
        const val Outline = 0.4f
        const val Pressed = 0.4f
        const val Fill = 0.6f
        const val Scrim = 0.65f
        /** The veil of the theme's ground under words that lie on a picture: where they start, and at its foot. */
        const val PictureWords = 0.6f
        const val PictureFoot = 0.8f
        const val Played = 0.5f
        const val Surface = 0.05f
        /** A button's hairline: the words' colour, faint while disabled; a toggle that is on has an accent one. */
        const val Edge = 0.12f
        const val EdgeOff = 0.07f
        const val EdgeOn = 0.5f
        /** The light on a raised button: a line of white along its top, a little white under it and a little black towards the foot. */
        const val SheenLine = 0.12f
        const val SheenTop = 0.04f
        const val SheenShade = 0.10f
        /** The same on a pale fill (brighter than [SheenPale] as it lies on the page): a brighter line and hardly any shade. */
        const val SheenLineLight = 0.70f
        const val SheenTopLight = 0.30f
        const val SheenShadeLight = 0.04f
        const val SheenPale = 0.5f
        /** The colour of its first cover, at the foot of one of Home's three cards. */
        const val Card = 0.4f
    }
    /** How quiet "quieter" may be set, in percent of the volume. */
    object Interrupt {
        const val QuietLeast = 10
        const val QuietMost = 80
        const val QuietStep = 5
    }
    /** The second colour of every gradient, in degrees of hue (`secondColour`; the computer's `theme::second`). */
    object Second {
        const val Turn = 40f
        const val OrangeFrom = 14f
        const val OrangeTo = 40f
        const val Edge = 4f
    }
    /** The flowing gradient behind the top of Home and on the shuffle cards (the computer's `theme::grain`). */
    object FlowField {
        const val Low = 0.2f
        const val Tail = 0.12f
        const val Headroom = 0.9f
        const val Grain = 0.08f
        const val Speed = 0.25f
        /** The shuffle cards drift more slowly: several small ones moving fast together is tiring to look at. */
        const val CardSpeed = 0.12f
        const val Still = 3f
        const val Turn = 600.0
        /** How often it is drawn anew, how many times smaller than its place, and the side of the tile its grain repeats in. */
        const val FrameMillis = Motion.Beat
        const val Shrink = 4
        const val GrainTile = 192
        const val SeedX = 3.17f
        const val SeedY = 1.91f
        /** What the words over it must reach against its brightest part. */
        const val Words = 4.5f
        /** How much of Home's stays whole before it thins out to nothing. */
        const val HomeFadeFrom = 0.55f
    }

    object Plate {
        /** The share of the cover's colour at the box's start; the end has all of it. */
        const val Dim = 0.75f
        const val Words = 4.5f
        /** The dimmed box of the current place: how much of the accent lies over the bar's ground at its start and at its end. */
        const val PlaceFrom = 0.17f
        const val PlaceTo = 0.35f
        /** The dots: the checker they stand in, their side, how far they go towards white, in how many steps, and the wave over them. */
        val Cell = 4.dp
        val Dot = 2.dp
        const val Lift = 0.35f
        const val Levels = 8
        const val Twinkle = 0.9f
        const val Scatter = 2f
        const val FrameMillis = 99L
    }

    object Glow {
        const val Stops = 12
        /** How much of a glow's round is drawn: its rim is already nothing, and some graphics chips draw a hairline of full colour on it. */
        const val Drawn = 0.98f
        /** A page glow: half its width, and how far up its centre sits (it is that tall above and below). */
        const val Wide = 0.62f
        const val Rise = 0.42f
        /** The player bar's fill, the desktop's: the least and the most of it anywhere (nowhere is left bare). */
        /** The user's strength for the player bar's colour, in percent. */
        const val StrengthLeast = 25
        const val StrengthMost = 150
        const val StrengthStep = 5
        const val FillFloor = 0.14f
        const val FillPeak = 0.32f
        /** The phone's mini player is a small part of a dark screen: its colour is laid on this much stronger (the words are held to it). */
        const val MiniStrength = 1.35f
        /** The full player's panel, whose colour is the player's own mark. */
        const val PanelStrength = 1.6f
        /** However strong it is asked for, never more of the colour than this: past it no words could be read in every theme. */
        const val FillMost = 0.5f
        /** A colour brighter than this is laid on thinner, down to this share of its strength, so words stay readable. */
        const val FillLight = 0.5f
        const val FillLeast = 0.55f
        /** Where the colours stand while nothing plays, and one cycle. */
        const val StillAt = 0.1f
        const val TurnMs = 40_000
        /** Orbit: the flat circle the two rounds travel and how far each reaches, in shares of the bar. */
        const val OrbitX = 0.34f
        const val OrbitY = 0.55f
        const val ReachX = 0.34f
        const val ReachY = 1.4f
        /** How finely the fill is drawn. */
        const val Cols = 48
        const val Rows = 6
    }
    object Viz {
        const val Attack = 0.02f
        const val FallBase = 0.35f
        const val FallGravity = 1.6f
        const val CapHold = 0.35f
        const val CapGravity = 2.4f
        const val CapMix = 0.55f
        /** The gradient up a bar (as the old Gradient way had it): the alpha at the foot and the tip, how fast the colour drifts between the accent and the accent turned (radians a second) and how far apart neighbours are in it. */
        const val BarFoot = 0.9f
        const val BarTip = 0.45f
        const val Flow = 0.6f
        const val FlowStep = 0.35f
        const val BarsMin = 6
        const val BarsMax = 24
        val BarSlot = 24.dp
        val DotSlot = 12.dp
        const val DotsMax = 32
        const val DotRowsMin = 4
        const val DotRowsMax = 24
        /** A dot that is not lit. */
        const val DotOff = 0.5f
        const val Spokes = 48
        const val Hole = 0.35f
        const val WaveFill = 0.22f
        const val WaveEcho = 0.35f
        val PickW = 136.dp
        /** Samples that have not changed for this long (seconds) are not playing; with nothing to show, how often it looks again. */
        const val StillAfter = 0.25f
        const val IdlePollMs = 100L
        /** The visualizer's time starts again here (100 turns, so every speed joins up). */
        const val Wrap = 628.3185f
        // The ways in space (the computer's `theme::viz`): the history they read, the room of one point, the ground, the round
        // ones, the layers, and the lines and points.
        const val Columns = 32
        const val Pitches = 16
        const val ColumnsPerSecond = 16f
        val MeshSlot = 12.dp
        const val AcrossMin = 20
        const val AcrossMax = 40
        const val DeepMin = 10
        const val DeepMax = 24
        const val ZNear = 1f
        const val ZFar = 5f
        const val GroundHalf = 3f
        const val Hill = 0.9f
        const val Eye = 1.4f
        const val EyeLow = 1.05f
        const val Horizon = 0.22f
        const val HorizonMid = 0.5f
        const val DiscW = 0.46f
        const val DiscH = 0.85f
        const val LayerRound = 0.96f
        const val JagFloor = 0.6f
        const val JagAlong = 2.4f
        const val JagAcross = 1.7f
        const val ArmAlpha = 0.6f
        const val Focal = 0.7f
        const val RingsMin = 8
        const val RingsMax = 20
        const val Round = 56
        const val Perspective = 0.25f
        const val PoolTilt = 0.55f
        const val VortexTilt = 0.5f
        const val WaveLift = 0.22f
        const val Twist = 2.6f
        const val VortexSpin = 0.25f
        const val Funnel = 0.45f
        const val LayerLines = 7
        const val LayerHalf = 0.42f
        const val LayerThick = 0.05f
        const val LayerLift = 0.16f
        const val LayerApart = 0.3f
        const val LayerBehind = 0.35f
        const val MeshFar = 0.18f
        const val MeshNear = 0.9f
        const val MeshThicken = 0.5f
        const val SpeckMin = 0.7f
        const val SpeckMax = 2.5f
        const val ArmEvery = 6
    }
    object Dots {
        val Pitch = 4.dp
        val Side = 2.dp
        val MinTile = 32.dp
        const val RunIn = 0.45f
        const val Width = 0.17f
        const val Bend = 0.07f
        const val BendTurns = 3.2f
    }
    const val TvText = 1.2f
    /** From this text size on, two cards side by side go under each other. */
    const val TextLarge = 1.3f
    /** The player beside the page takes this share of a television's window (between `PanelLow` and `Size.TvPanel`). */
    const val TvPanelShare = 0.36f
    /** A remote's Left and Right seek by a tenth of the song, never under ten seconds or over a minute. */
    const val TvSeekParts = 10
    const val TvSeekLeastMs = 10_000L
    const val TvSeekMostMs = 60_000L
    /** Sizes that are not on the spacing scale. */
    object Size {
        val IconXS = 12.dp
        val IconS = 16.dp
        val IconM = 20.dp
        /** The hairline square around the icon of an empty state: on a page, and in a list or a section of one. */
        val EmptyMark = 64.dp
        val EmptyMarkS = 40.dp
        val IconL = 24.dp
        val Badge = 14.dp
        val GlyphEmpty = 48.dp
        val GlyphCover = 64.dp
        val SeekBar = 3.dp
        val SeekWave = 32.dp
        val SeekWaveSwing = 3.dp
        val Dock = 56.dp
        /** The least the current place's box is wide, where the icons beside it leave the room. */
        val PlaceOpen = 128.dp
        /** The least the bar of a selection is high. */
        val ActionBar = 56.dp
        val AvatarS = 32.dp
        val AvatarM = 44.dp
        val AvatarL = 48.dp
        val PartySlot = 72.dp
        val ListenRow = 72.dp
        val TileMin = 112.dp
        val TileMax = 160.dp
        val HomeTileMax = 176.dp
        val Form = 400.dp
        /** The full player's panel: the transport and the row of cells under it (on a low screen `Bar` and `ActionBar`). */
        val Transport = 88.dp
        val PanelCell = 60.dp
        val Panel = 380.dp
        val PanelLow = 320.dp
        val EqualizerH = 280.dp
        val EqualizerKnob = 6.dp
        val Bubble = 280.dp
        val ComposerMin = 24.dp
        val ComposerMax = 120.dp
        val QuoteH = 28.dp
        val NameBox = 72.dp
        val SmallCard = 88.dp
        val AlbumCard = 172.dp
        /** The least room for a name beside a picture; with less the box goes under it. */
        val NameLeast = 140.dp
        /** The box under a picture as wide as the page (an artist's). */
        val NameBoxLarge = 80.dp
        /** How far the colour behind a head reaches down over the first songs. */
        val HeadGlow = 200.dp
        val ProfileCard = 136.dp
        /** The most played artist's picture in a profile, and the column of the ranks after it. */
        val FirstArtist = 120.dp
        val RankW = 40.dp
        val ArtistPicture = 300.dp
        /** Home's front album and the ones beside it. */
        val HomeFront = 220.dp
        val HomeBeside = 140.dp
        /** How far down Home the flowing gradient reaches, under the header. */
        val HomeGlow = 340.dp
        /** A small album card and a wide artist picture in a row that scrolls sideways, and that picture's height. */
        val HomeWide = 232.dp
        val HomeWideH = 140.dp
        /** The covers fanned in the leading shuffle card, and in the two small ones at most. */
        val FanLead = 148.dp
        val FanSmall = 92.dp
        /** The shape of an artist's wide picture (width to height). */
        const val WideShape = 1.53f
        /** Which part of a portrait a wide picture keeps: -1 its top, 0 its middle. */
        const val FaceBias = -0.6f
        /** A song on a card of its own, and on its album's page (no cover). */
        val SongCard = 68.dp
        val SongCardSlim = 56.dp
        /** The card of a kind of music (Shuffle, the Library): the part its covers stand in, on the leading card and on the others, and the least its foot with the name is high. */
        val KindLead = 136.dp
        val Kind = 88.dp
        val KindFoot = 56.dp
        /** The player: the least its cover is high, and the room the line being sung takes under it. */
        val CoverLeast = 160.dp
        val UnderCover = 56.dp
        /** The bar that shows how far the update download is. */
        val DownloadBar = 8.dp
        val VisualizerGap = 4.dp
        val VisualizerMin = 2.dp
        val VisualizerLine = 3.dp
        val GripDot = 1.6.dp
        val PopupS = 300.dp
        val PopupM = 340.dp
        val PopupL = 400.dp
        val CodeFrame = 320.dp
        /** The icon at the start of a row of a menu or a sheet. */
        val MenuIcon = 20.dp
        /** The playing bars over a cover, and how far a row is swiped before it acts. */
        val PlayingBars = 16.dp
        val SwipeReach = 72.dp
        /** How far to the side a finger goes before it is a swipe and no scroll, and how far a page is then swiped before it changes. */
        val SwipeStart = 24.dp
        val PageReach = 96.dp
        /** The cover on Home's hero card. */
        val HomeHero = 72.dp
        /** The least a tile of a library grid is wide. */
        val GridTile = 150.dp
        val Hairline: androidx.compose.ui.unit.Dp get() = Themes.now.frame
        val HexField = 112.dp
        val ThemeBand = 64.dp
        val PickerSquare = 160.dp
        val PickerHue = 16.dp
        val CornerTile = 88.dp
        val CornerShapeW = 44.dp
        val CornerShapeH = 28.dp
        val ThemeDot = 8.dp
        val PickerMark = 8.dp
        val CoverLarge = 64.dp
        /** The logo on the first screen and while the library is read. */
        val SetupLogo = 40.dp
        /** The wordmark in the top strip. */
        val BarLogo = 20.dp
        /** A grid of theme cards narrower than this holds one in a row. */
        val CardsNarrow = 300.dp
        /** The room a screen's rounded corner is taken to need where the system does not tell its radius (before Android 12). */
        val CornerFallback = 12.dp
        val HeaderH = 64.dp
        /** A profile's three section tabs: their height and the line under the chosen one. */
        val SectionTabH = 64.dp
        val SectionTabLine = 3.dp
        val NumberField = 64.dp
        val Rail = 2.dp
        val Scrollbar = 3.dp
        val Switch = 20.dp
        val Grip = 20.dp
        val Dot = 8.dp
        val Avatar = 40.dp
        val Row = 56.dp
        /** A song, a queue entry or a settings card: two lines beside a cover. */
        val SongRow = 64.dp
        /** The party strip over the mini player and in the full player: a full touch target (the user's choice). */
        val PartyStrip = 48.dp
        /** The cover in a row of a list. */
        val RowArt = 48.dp
        val Bar = 72.dp
        /// Room a header keeps free beside the widget shortcut: the button and the page margin (`Se.m`) it stands off the edge.
        val DockRoom = 64.dp
        val Chip = 32.dp
        /** What a page keeps free under its end while Apply and Discard float over it: their card and its distance from the edge. */
        val ApplyFloatRoom = 96.dp
        val ButtonIcon = 20.dp
        /** The most a bottom sheet grows, and the room the name of the full player's mode needs. */
        val SheetMax = 480.dp
        val ModeName = 90.dp
        val ListEnd = 88.dp
        val Detail = 120.dp
        val NavRail = 88.dp
        val TvSafeH = 48.dp
        val TvSafeV = 28.dp
        /** The most the player beside the page takes on a television (the least is `PanelLow`); see `tvPanelWidthDp`. */
        val TvPanel = 480.dp
        val TvRing = 3.dp
        /** A television's tiles may be this much wider than a phone's. */
        val TvTileMax = 240.dp
        val Content = 520.dp
        /** The widest a notice or the update box grows. */
        val NoticeMax = 400.dp
    }
    object Wave {
        const val Cycles = 1f
    }

    object Motion {
        /** What moves only for looks is drawn on these beats (ms), not at the screen's own rate: soft colours, and small sharp things. */
        const val Beat = 66L
        const val QuickBeat = 33L
        /** How long something may take to come before its place shows that it is loading. */
        const val WaitAfter = 120L
        /** One roll of that wave, and how long it takes to start and to settle. */
        const val SeekRoll = 2400
        const val SeekSettle = 400
        /** The progress line between readings of the song's place: how gently it leans towards each, how far past a
         * still one it may go, and how far off it must be to jump. */
        const val SeekCatch = 2000
        const val SeekLead = 1200
        const val SeekSnap = 1500
        const val State = 220
        const val Accent = 800
        const val SupportWait = 3000L
        /** How long a removed song can be put back. */
        const val Undo = 6000L
        /** A wash, a colour or an icon changing (`motion.hover`). */
        const val Hover = 160
        /** A button's surface and words changing, and a pressed button coming back (`motion.button`). */
        const val Button = 150
        const val PressScale = 0.97f
        /** Something appearing, the same leaving, and a page or tab arriving (`motion.enter`, `motion.leave`, `motion.page`). */
        const val Enter = 220
        const val Leave = 140
        const val Page = 240
        /** How far in something that arrives starts, so its first frame is never a flash (`motion.popup_from`). */
        const val PopupFrom = 0.2f
        const val Notice = 3600
        /** How long a notice with a party invitation stays (`motion.invite_notice`): it has to be read and answered. */
        const val InviteNotice = 20000
        /** One sweep of the band over a placeholder that is waiting for its content. */
        const val Shimmer = 1400
        /** One pass of the wave across the dots of a cover still loading. */
        const val DotWave = 2400
        /** A tab, or a page's content, sliding to its place. */
        const val Slide = 350
        /** One turn of the keep-offline ring while a song arrives. */
        const val Turn = 1100
        /** One turn of the playing bars, and one breath of the glow behind the player's cover (`motion.glow`). */
        const val Bars = 900
        const val Breathe = 12_000
    }
    object Fan {
        /** An outer cover's tilt away from the middle, in degrees: at rest, and with the covers spread (a finger on the card). */
        const val Tilt = 8f
        const val TiltSpread = 3f
        /** How far an outer cover's middle is from the middle one, how much lower it sits, and the room its tilt takes: shares of a cover's side. */
        const val Rest = 0.17f
        const val Spread = 0.33f
        const val Drop = 0.06f
        const val TiltRoom = 0.08f
        /** How much of the middle cover the card's foot cuts off. */
        const val Hidden = 0.3f
        // Two shuffle cards' colours closer than this in hue look alike; a colour that has to be made up is turned this far.
        const val HueNear = 35f
        const val HueTurn = 70f
        const val Grey = 0.15f
        const val TurnedSaturation = 0.5f
    }
}

/** Phosphor glyphs (the same code points as the desktop app's `ph`). */
object Ph {
    const val CARET_UP = '\uE13C'
    /** The way to a whole list (a section header's Show all). Not the carets: those stay previous and next. */
    const val ARROW_RIGHT = '\uE06C'
    const val SLIDERS_HORIZONTAL = '\uE432'
    const val PLUGS_CONNECTED = '\uEB5A'
    const val DATABASE = '\uE1DE'
    const val PALETTE = '\uE6C8'
    const val DOWNLOAD_SIMPLE = '\uE20C'
    const val SUN = '\uE472'
    const val ARROWS_CLOCKWISE = '\uE094'
    const val NEWSPAPER = '\uE344'
    const val HEART = '\uE2A8' // settings: support Vizamba
    const val WAVEFORM = '\uE802'
    const val LINK = '\uE2E2'
    const val CLOUD_CHECK = '\uE1B0'
    const val FILES = '\uE710'
    const val TRANSLATE = '\uE4A2'
    const val SPARKLE = '\uE6A2'
    const val TEXT_AA = '\uE6EE'
    const val SQUARE = '\uE45E'
    const val SWATCHES = '\uE5B8'
    const val PULSE = '\uE000'
    const val CLOUD_ARROW_DOWN = '\uE1AC'
    const val HARD_DRIVES = '\uE2A0'
    const val ARROW_LINE_DOWN = '\uE05C'
    const val ARROW_SQUARE_OUT = '\uE5DE'
    const val ARROW_COUNTER_CLOCKWISE = '\uE038'
    const val INTERSECT = '\uE2D2'
    const val MAGIC_WAND = '\uE6B6'
    /** A smart playlist: a list that is made by a search. */
    const val LIST_MAGNIFYING_GLASS = '\uEBE0'
    const val BELL_RINGING = '\uE5E8'
    const val HEADPHONES = '\uE2A6'
    const val HEADSET = '\uE584'
    const val EAR = '\uE70C'
    const val CAR_PROFILE = '\uE8CC'
    const val SPEAKER_HIFI = '\uEA08'
    const val HOURGLASS_SIMPLE = '\uE2BA'
    const val IMAGES = '\uE836'
    const val WRENCH = '\uE5D4'
    const val BUG = '\uE5F4'
    const val BROOM = '\uEC54'
    const val WIFI_HIGH = '\uE4EA'
    const val PLAY = ''
    const val PAUSE = ''
    const val HOUSE = ''
    const val BOOKS = ''
    const val SEARCH = ''
    const val USER = ''
    const val MUSIC_NOTES = ''
    const val PLAYLIST = '\ue6aa'
    const val CARET_LEFT = ''
    const val QUOTES = '\ue660'
    const val DOTS_THREE = '\ue1fe'
    const val DOWNLOAD = '\ue20c'
    const val DICE = '\ue1ee'
    const val CLOUD_SLASH = '\ue1b6'
    const val CHECK = '\ue182'
    const val CHECK_CIRCLE = '\ue184'
    const val CHECK_SQUARE = '\ue186'
    const val SELECTION_ALL = '\ue746'
    const val TRASH = '\ue4a6'
    const val CHART_BAR = '\ue150'
    const val SLIDERS = '\ue432'
    const val MOON = '\ue330'
    const val PLUS = '\ue3d4'
    const val USERS = '\ue4d6'
    const val USER_PLUS = '\ue4d0'
    const val USER_MINUS = '\ue4ce'
    const val SMILEY = '\ue436'
    const val ARROW_BEND_UP_LEFT = '\ue024'
    const val EYE_SLASH = '\ue224'
    const val CROWN = '\ue614'
    const val USERS_THREE = '\ue68e'
    const val USER_GEAR = '\ue4cc'
    const val SHARE_NETWORK = '\ue408'
    /** Start radio from a song (similar songs). */
    const val RADIO = '\ue77e'
    /** The Radio tab (internet radio stations); `RADIO` is Start radio, from a song. */
    const val BROADCAST = '\ue0f2'
    /** Share a link to a song, album or playlist. */
    const val SHARE = '\ue406'
    const val SIGN_OUT = '\ue42a'
    const val PROHIBIT = '\ue3de'
    const val ARROWS_DOWN_UP = '\ue098'
    const val MINUS = '\ue32a'
    const val SKIP_BACK = '\ue5a4'
    const val SKIP_FORWARD = '\ue5a6'
    const val SHUFFLE = '\ue422'
    const val REPEAT = '\ue3f6'
    const val REPEAT_ONCE = '\ue3f8'
    const val STAR = '\ue46a'
    const val QUEUE = '\ue6ac'
    const val CARET_DOWN = '\ue136'
    const val ARROW_ELBOW_DOWN_RIGHT = '\ue046'
    const val VINYL_RECORD = '\uecac'
    const val MICROPHONE_STAGE = '\ue75c'
    const val GEAR = '\ue270'
    const val QR_CODE = '\ue3e6' // sign in with a code
    const val LAPTOP = '\ue586' // a computer
    const val DEVICE_MOBILE = '\ue1e0' // this phone, a phone
    const val DEVICES = '\ueba4' // your devices: play somewhere else
    const val LIST_PLUS = '\ue2f8'
    const val CLOCK_COUNTER_CLOCKWISE = '\ue1a0'
    const val FOLDER_OPEN = '\ue256'
    const val GLOBE = '\ue288'
    const val PENCIL_SIMPLE = '\ue3b4'
    const val INFO = '\ue2ce'
    const val CARET_RIGHT = '\ue13a'
    const val WARNING = '\ue4e0'
    const val X = ''
}

/** The caret towards the end of a line ([end]: into a page, next) or its start (back): the other way round in a right-to-left language. */
fun caret(end: Boolean, rtl: Boolean): Char = if (end != rtl) Ph.CARET_RIGHT else Ph.CARET_LEFT

/** Is this screen laid out from right to left? */
@Composable
fun isRtl(): Boolean = androidx.compose.ui.platform.LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Rtl

@Composable
fun caretStart(): Char = caret(end = false, rtl = isRtl())

@Composable
fun caretEnd(): Char = caret(end = true, rtl = isRtl())

/** What moving a place one step along its row is called: it says the side it goes to on the screen. */
@Composable
fun moveWords(end: Boolean): String = if (end != isRtl()) tr("Move right") else tr("Move left")

/** A one-pixel line on the chosen sides only: a panel that touches the edge of the screen has no stroke there. */
fun Modifier.edge(color: Color = Se.Line, top: Boolean = false, right: Boolean = false, bottom: Boolean = false, left: Boolean = false): Modifier = this.drawBehind {
    val w = 1.dp.toPx()
    if (top) drawRect(color, topLeft = Offset(0f, 0f), size = Size(size.width, w))
    if (bottom) drawRect(color, topLeft = Offset(0f, size.height - w), size = Size(size.width, w))
    if (left) drawRect(color, topLeft = Offset(0f, 0f), size = Size(w, size.height))
    if (right) drawRect(color, topLeft = Offset(size.width - w, 0f), size = Size(w, size.height))
}

@Composable
fun Icon(glyph: Char, color: Color = Se.Secondary, size: Dp = 24.dp, modifier: Modifier = Modifier) {
    Text(glyph.toString(), style = TextStyle(fontFamily = Se.Phosphor, fontSize = with(androidx.compose.ui.platform.LocalDensity.current) { size.toSp() }, color = color), modifier = modifier.clearAndSetSemantics {})
}

@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class, androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun IconButton(glyph: Char, description: String, color: Color = Se.Secondary, on: Boolean? = null, enabled: Boolean = true, why: String? = null, cell: Boolean = false, size: Dp = Se.Size.IconL, onClick: () -> Unit) {
    // On a name box the box's own ink takes the place of every colour.
    val ink = LocalInk.current
    val label = androidx.compose.material3.rememberTooltipState()
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val hold = holdHaptic()
    val source = androidx.compose.runtime.remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    // The button's own long press shows the label (not the box's), so letting go afterwards never presses the button too. The label is
    // made the first time it is asked for: a list has a button in every row.
    var said by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }
    Box(
        Modifier.gives(source, enabled).then(if (cell) Modifier.fillMaxSize() else Modifier.size(Se.Target))
            .then(if (on == true) Modifier.background((ink ?: Se.Accent).copy(alpha = Se.Tint.On), if (cell) androidx.compose.ui.graphics.RectangleShape else Se.Soft) else Modifier)
            .semantics { contentDescription = description; if (on != null) selected = on; if (!enabled) { disabled(); if (why != null) stateDescription = why } }
            .combinedClickable(
                interactionSource = source,
                indication = if (enabled || Tv.on.value) LocalIndication.current else null,
                onClickLabel = description,
                onClick = { if (enabled || why != null) onClick() },
                onLongClick = { hold(); said = true; scope.launch { label.show() } },
            ),
        contentAlignment = Alignment.Center,
    ) {
        FadingIcon(glyph, if (ink != null) ink.copy(alpha = if (enabled) 1f else Se.Tint.Outline) else if (enabled) color else Se.Disabled, size)
        if (said) androidx.compose.material3.TooltipBox(
            positionProvider = androidx.compose.material3.TooltipDefaults.rememberPlainTooltipPositionProvider(),
            state = label,
            modifier = Modifier.matchParentSize(),
            focusable = false,
            enableUserInput = false,
            tooltip = { Text(description, style = Se.Caption.copy(color = Se.Primary), modifier = Modifier.background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(horizontal = Se.s, vertical = Se.xs)) },
        ) { Box(Modifier.fillMaxSize()) }
    }
}

@Composable
fun ShowAllButton(onClick: () -> Unit) {
    val rtl = androidx.compose.ui.platform.LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Rtl
    Box(Modifier.graphicsLayer { scaleX = if (rtl) -1f else 1f }) { IconButton(Ph.ARROW_RIGHT, tr("Show all"), Se.Secondary, onClick = onClick) }
}

/** A control's glyph: it cross-fades when it changes and its colour blends (`motion.hover`). */
@Composable
@OptIn(androidx.compose.animation.ExperimentalAnimationApi::class)
fun FadingIcon(glyph: Char, color: Color, size: Dp = Se.Size.IconL) {
    val ink = blended(color)
    // Most icons never change: what fades them is only made for one that does.
    val first = remember { glyph }
    val changed = remember { booleanArrayOf(false) }
    if (glyph != first) changed[0] = true
    if (!changed[0]) { Icon(glyph, ink, size); return }
    val shown = remember { androidx.compose.animation.core.MutableTransitionState(first) }
    shown.targetState = glyph
    androidx.compose.animation.core.rememberTransition(shown, "glyph").Crossfade(animationSpec = seTween(Se.Motion.Hover)) { Icon(it, ink, size) }
}

@Composable
fun WordsButton(words: String, primary: Boolean = false, enabled: Boolean = true, modifier: Modifier = Modifier, on: Boolean = false, small: Boolean = false, icon: Char? = null, live: Boolean = true, wrap: Boolean = false, onClick: () -> Unit) {
    val face = buttonLook(primary, on, enabled)
    val ink = blended(face.ink)
    val fill = blended(face.fill)
    val edge = blended(face.edge)
    val source = androidx.compose.runtime.remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    // While the box it is in is leaving (`live` false) it looks as it did and takes no touch.
    val press = if (live) Modifier.clickable(source, indication = null, enabled = enabled, onClick = onClick) else Modifier
    // The press is drawn on the button's face: a primary one is filled with the accent, so its press is a shade on the fill.
    val wash = Modifier.indication(source, if (primary) PressShade else androidx.compose.foundation.LocalIndication.current)
    val style = Se.ButtonText.copy(color = ink)
    if (small) {
        // Drawn 32 dp high (next to a title, where 48 dp would crowd what is under it); the touch target is still 48 dp.
        Box(modifier.heightIn(min = Se.Target).then(press).padding(horizontal = Se.xs), contentAlignment = Alignment.Center) {
            Box(Modifier.gives(source, enabled).heightIn(min = Se.Size.Chip).buttonFace(fill, edge).then(wash).padding(horizontal = Se.m), contentAlignment = Alignment.Center) {
                Text(words.upper(), style = style, maxLines = 1, softWrap = false, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
            }
        }
        return
    }
    Box(
        modifier
            .gives(source, enabled)
            .heightIn(min = Se.Target)
            .buttonFace(fill, edge)
            .then(press)
            .then(wash)
            .padding(horizontal = Se.m, vertical = if (wrap) Se.xs else 0.dp),
        contentAlignment = Alignment.Center,
    ) {
        androidx.compose.foundation.layout.Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(Se.xs)) {
            icon?.let { FadingIcon(it, ink, Se.Size.ButtonIcon) }
            // `wrap`: a choice whose words are long takes a second line instead of being cut.
            Text(words.upper(), style = style, maxLines = if (wrap) 3 else 1, softWrap = wrap, textAlign = if (wrap) androidx.compose.ui.text.style.TextAlign.Center else null, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
        }
    }
}

/** A quiet button: no frame, a way out (CANCEL, LATER). */
@Composable
fun QuietButton(words: String, modifier: Modifier = Modifier, live: Boolean = true, onClick: () -> Unit) {
    val source = androidx.compose.runtime.remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val press = if (live) Modifier.clickable(source, indication = androidx.compose.foundation.LocalIndication.current, onClick = onClick) else Modifier
    Box(modifier.gives(source).heightIn(min = Se.Target).then(press).padding(horizontal = Se.m), contentAlignment = Alignment.Center) {
        Text(words.upper(), style = Se.ButtonText.copy(color = Se.Secondary), maxLines = 1, softWrap = false, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
    }
}

/** The label of a section: its own padding is for the caller to give, so labels line up with the content. */
@Composable
fun SectionLabel(words: String, modifier: Modifier = Modifier) {
    Text(words.upper(), style = Se.Label, modifier = modifier.fillMaxWidth().padding(vertical = Se.xs))
}

@Composable
fun SeSwitch(on: Boolean, enabled: Boolean = true, label: String? = null, interactive: Boolean = true, onChange: (Boolean) -> Unit) {
    val x by androidx.compose.animation.core.animateDpAsState(if (on) Se.Size.Switch else 0.dp, seTween(Se.Motion.State, androidx.compose.animation.core.FastOutSlowInEasing), label = "switch")
    val track = if (!enabled) Se.Line else if (on) Se.Accent.copy(alpha = Se.Tint.Fill) else Se.Track
    val tick = tickHaptic()
    val source = androidx.compose.runtime.remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    // `toggleable`, not `clickable`: a screen reader then says "on" or "off", not only that it is a switch.
    val behaviour = if (interactive) {
        Modifier.toggleable(value = on, interactionSource = source, indication = androidx.compose.foundation.LocalIndication.current, enabled = enabled, role = androidx.compose.ui.semantics.Role.Switch) { tick(); onChange(it) }
            .then(if (label != null) Modifier.semantics { contentDescription = label } else Modifier)
    } else {
        Modifier.clearAndSetSemantics {}
    }
    Box(Modifier.size(Se.Target).then(behaviour), contentAlignment = Alignment.Center) {
        // A track that is on is filled with the accent: its press is a shade on it.
        Box(Modifier.size(Se.Size.Switch * 2, Se.Size.Switch).background(track, Se.Soft).then(if (on && interactive) Modifier.indication(source, PressShade) else Modifier)) {
            Box(Modifier.offset(x = x).size(Se.Size.Switch).background(if (!enabled) Se.Disabled else if (on) Se.Accent else Se.Primary, Se.Soft))
        }
    }
}

/** A settings row with words and a switch. */
@Composable
fun SwitchRow(words: String, on: Boolean, detail: String? = null, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    // The row is the toggle (a screen reader reads its words, its detail and "on" or "off" as one thing, and the whole row can be
    // pressed); the switch drawn in it is only the picture of the state.
    val tick = tickHaptic()
    androidx.compose.foundation.layout.Row(Modifier.fillMaxWidth().toggleable(value = on, enabled = enabled, role = androidx.compose.ui.semantics.Role.Switch) { tick(); onChange(it) }.rowRoom().heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically) {
        androidx.compose.foundation.layout.Column(Modifier.weight(1f).padding(end = Se.s)) {
            Text(words, style = Se.Body.copy(color = if (enabled) Se.Primary else Se.Disabled))
            // Faded, this line says why, so it stays readable.
            if (detail != null) Text(detail, style = Se.Caption)
        }
        SeSwitch(on, enabled, interactive = false, onChange = onChange)
    }
}

@Composable
fun SeMenu(expanded: Boolean, onDismiss: () -> Unit, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    androidx.compose.material3.DropdownMenu(
        expanded = expanded, onDismissRequest = onDismiss, containerColor = Se.Overlay, shape = Se.Soft,
        tonalElevation = 0.dp, shadowElevation = 0.dp, border = androidx.compose.foundation.BorderStroke(Se.Size.Hairline, Se.Strong), content = content,
    )
}

@Composable
fun TabStrip(tabs: List<Pair<Char?, String>>, selected: Int, fill: Boolean = false, sections: TextStyle? = null, onSelect: (Int) -> Unit) {
    val scroll = androidx.compose.foundation.rememberScrollState()
    val places = androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateMapOf<Int, Pair<Int, Int>>() }
    var viewport by androidx.compose.runtime.remember { androidx.compose.runtime.mutableIntStateOf(0) }
    // Places of tabs that are gone (the list got shorter) are forgotten, so that none is ever taken for a tab that is there.
    androidx.compose.runtime.LaunchedEffect(tabs.size) { places.keys.removeAll { it >= tabs.size } }
    val place = places[selected]
    val glide = seTween<Float>(Se.Motion.Slide, androidx.compose.animation.core.FastOutSlowInEasing)
    // Made once the chosen tab's place is known, so the line never slides in from the edge when the strip comes into view.
    val x = if (place == null) 0f else androidx.compose.animation.core.animateFloatAsState(place.first.toFloat(), glide, label = "tab-x").value
    val bar = if (place == null) 0f else androidx.compose.animation.core.animateFloatAsState(place.second.toFloat(), glide, label = "tab-w").value
    // The chosen tab slides to the middle (as far as the strip can go), also the first time, when the page opens on a tab far along.
    androidx.compose.runtime.LaunchedEffect(selected, place, viewport) {
        if (!fill && place != null && viewport > 0) scroll.animateScrollTo((place.first + place.second / 2 - viewport / 2).coerceIn(0, scroll.maxValue), glide)
    }
    Box(Modifier.fillMaxWidth().edge(Se.Line, bottom = true).onSizeChanged { viewport = it.width }.then(if (fill) Modifier else Modifier.horizontalScroll(scroll))) {
        androidx.compose.foundation.layout.Row {
            tabs.forEachIndexed { i, (glyph, name) -> androidx.compose.runtime.key(name) {
                val on = i == selected
                val ink by androidx.compose.animation.animateColorAsState(if (on) Se.Accent else Se.Secondary, seTween(Se.Motion.State, androidx.compose.animation.core.FastOutSlowInEasing), label = "tab-ink")
                // Tabs that share the width give it to their words: the narrow side room leaves a long label whole in a small popup.
                val cell = Modifier.heightIn(min = if (sections != null) Se.Size.SectionTabH else Se.Target + Se.xs)
                    .then(if (sections != null) Modifier.semantics { this.selected = on; role = androidx.compose.ui.semantics.Role.Tab } else Modifier)
                    .onGloballyPositioned { places[i] = it.positionInParent().x.toInt() to it.size.width }
                    .clickable { onSelect(i) }.padding(horizontal = if (fill) Se.xs else Se.m)
                if (sections != null) androidx.compose.foundation.layout.Column(cell.weight(1f).padding(vertical = Se.xs), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                    if (glyph != null) { Icon(glyph, ink, Se.Size.IconL); androidx.compose.foundation.layout.Spacer(Modifier.size(Se.xxs)) }
                    Text(name, style = sections.copy(color = ink), maxLines = 2, textAlign = androidx.compose.ui.text.style.TextAlign.Center, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                } else androidx.compose.foundation.layout.Row(if (fill) cell.weight(1f) else cell, horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                    if (glyph != null) { Icon(glyph, ink, Se.Size.IconM); androidx.compose.foundation.layout.Spacer(Modifier.size(Se.xs)) }
                    Text(name.upper(), style = Se.Label.copy(color = ink), maxLines = 1, softWrap = false, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                }
            } }
        }
        val wide = with(androidx.compose.ui.platform.LocalDensity.current) { bar.toDp() }
        if (place != null) Box(Modifier.align(Alignment.BottomStart).offset { androidx.compose.ui.unit.IntOffset(x.toInt(), 0) }.size(wide, if (sections != null) Se.Size.SectionTabLine else Se.Size.Rail).background(Se.Accent))
    }
}

@Composable
fun EmptyState(glyph: Char, title: String, words: String, action: Pair<String, () -> Unit>? = null, modifier: Modifier = Modifier, compact: Boolean = false) {
    // A theme with its gradients on gives the square a little depth.
    val deep = Settings.gradients.value && Themes.now.gradients
    val square = Modifier.size(if (compact) Se.Size.EmptyMarkS else Se.Size.EmptyMark)
        .background(if (deep) Brush.verticalGradient(listOf(Se.Hover, Se.Raised)) else SolidColor(Se.Raised), Se.Soft)
        .border(Se.Size.Hairline, Se.Strong, Se.Soft)
    androidx.compose.foundation.layout.Column(modifier.fillMaxWidth().padding(if (compact) Se.m else Se.l), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(square, contentAlignment = Alignment.Center) { Icon(glyph, Se.Secondary, if (compact) Se.Size.IconM else Se.Size.IconL) }
        androidx.compose.foundation.layout.Spacer(Modifier.height(if (compact) Se.s else Se.m))
        Text(title, style = if (compact) Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold) else Se.Subtitle, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        androidx.compose.foundation.layout.Spacer(Modifier.height(Se.xs))
        Text(words, style = (if (compact) Se.Caption else Se.Body).copy(color = Se.Secondary, textAlign = androidx.compose.ui.text.style.TextAlign.Center))
        if (action != null) { androidx.compose.foundation.layout.Spacer(Modifier.height(Se.m)); WordsButton(action.first, primary = true, onClick = action.second) }
    }
}

fun Modifier.scrollbar(state: androidx.compose.foundation.lazy.LazyListState): Modifier = scrollThumb({ state.isScrollInProgress }) {
    val info = state.layoutInfo
    val items = info.visibleItemsInfo
    if (items.isEmpty() || info.totalItemsCount == 0) return@scrollThumb null
    val viewport = (info.viewportEndOffset - info.viewportStartOffset).toFloat()
    val average = items.sumOf { it.size }.toFloat() / items.size
    ScrollExtent(viewport, average * info.totalItemsCount, state.firstVisibleItemIndex * average + state.firstVisibleItemScrollOffset)
}

/** The same bar for a column that scrolls (a settings page); put it before `verticalScroll`, so it is drawn over what shows. */
fun Modifier.scrollbar(state: androidx.compose.foundation.ScrollState): Modifier = scrollThumb({ state.isScrollInProgress }) {
    if (state.maxValue == Int.MAX_VALUE) null else ScrollExtent(size.height, size.height + state.maxValue, state.value.toFloat())
}

/** How much shows, how much there is and how far it has moved, in pixels. */
private class ScrollExtent(val viewport: Float, val total: Float, val scrolled: Float)

private fun Modifier.scrollThumb(scrolling: () -> Boolean, extent: androidx.compose.ui.graphics.drawscope.DrawScope.() -> ScrollExtent?): Modifier = composed {
    val moving by androidx.compose.animation.core.animateFloatAsState(if (scrolling()) 1f else 0f, seTween(Se.Motion.State, androidx.compose.animation.core.FastOutSlowInEasing), label = "scrollbar")
    this.drawWithContent {
        drawContent()
        val at = extent() ?: return@drawWithContent
        if (at.total <= at.viewport * 1.05f) return@drawWithContent
        val thumb = (size.height * at.viewport / at.total).coerceAtLeast(Se.xl.toPx())
        val top = ((size.height - thumb) * (at.scrolled / (at.total - at.viewport)).coerceIn(0f, 1f))
        val colour = androidx.compose.ui.graphics.lerp(Se.Muted.copy(alpha = 0.4f), Se.Secondary, moving)
        drawRect(colour, Offset(size.width - Se.Size.Scrollbar.toPx(), top), Size(Se.Size.Scrollbar.toPx(), thumb))
    }
}

object ToTop {
    val asked = androidx.compose.runtime.mutableIntStateOf(0)
    fun ask() { asked.intValue++ }
}

/** A list further down than this jumps here first and glides the rest, so the way up stays short. */
private const val GLIDE_ITEMS = 8

/** Where a list is put before it glides to its top; 0 is the top itself (no glide: animations are off). */
internal fun glideFrom(firstVisible: Int, motion: Boolean): Int = if (motion) minOf(firstVisible, GLIDE_ITEMS) else 0

/** Runs `up` each time the top is asked for while this is on screen (never when it first comes on). */
@Composable
private fun OnToTop(up: suspend (motion: Boolean) -> Unit) {
    val asked = ToTop.asked.intValue
    val before = androidx.compose.runtime.remember { asked }
    val motion = motionOn()
    androidx.compose.runtime.LaunchedEffect(asked) { if (asked != before) up(motion) }
}

@Composable
fun ScrollsToTop(state: androidx.compose.foundation.lazy.LazyListState) = OnToTop { motion ->
    if (state.firstVisibleItemIndex > 0 || state.firstVisibleItemScrollOffset > 0) {
        state.scrollToItem(glideFrom(state.firstVisibleItemIndex, motion))
        if (motion) state.animateScrollToItem(0)
    }
}

@Composable
fun ScrollsToTop(state: androidx.compose.foundation.lazy.grid.LazyGridState) = OnToTop { motion ->
    if (state.firstVisibleItemIndex > 0 || state.firstVisibleItemScrollOffset > 0) {
        state.scrollToItem(glideFrom(state.firstVisibleItemIndex, motion))
        if (motion) state.animateScrollToItem(0)
    }
}

@Composable
fun ScrollsToTop(state: androidx.compose.foundation.ScrollState) = OnToTop { motion -> if (motion) state.animateScrollTo(0) else state.scrollTo(0) }

/** The one list: a lazy column with the thin scroll bar. */
@Composable
fun SeLazyColumn(
    modifier: Modifier = Modifier,
    state: androidx.compose.foundation.lazy.LazyListState = androidx.compose.foundation.lazy.rememberLazyListState(),
    contentPadding: androidx.compose.foundation.layout.PaddingValues = androidx.compose.foundation.layout.PaddingValues(0.dp),
    content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit,
) {
    ScrollsToTop(state)
    androidx.compose.runtime.LaunchedEffect(state.isScrollInProgress) { ListMotion.moving.value = state.isScrollInProgress }
    // (A list that goes away while it moves is not moving any more.)
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { ListMotion.moving.value = false } }
    androidx.compose.foundation.lazy.LazyColumn(modifier.scrollbar(state), state, contentPadding, content = content)
}

object Bp {
    val Compact = 440.dp
    val Wide = 720.dp
    /** From here the places are a rail and a player may sit beside the page. */
    val Rail = 600.dp
    /** From here (or `Wide` on a low screen) the player is a panel beside the page. */
    val Panel = 840.dp
    /** Under this height a screen is low (a phone on its side). */
    val LowH = 480.dp
    /** From here the full player on a low screen has two columns. */
    val TwoColumn = 560.dp
    /** Under this, covers in a grid stand two in a row. */
    val Phone = 360.dp
    /** Under this, tiles side by side become rows. */
    val Narrow = 320.dp
}

@Composable
fun tileMax(phone: Dp = Se.Size.TileMax): Dp = if (Tv.on.value) Se.Size.TvTileMax else phone

/** The width of the page's content, so a component can switch layout at a breakpoint. */
val LocalPageW = androidx.compose.runtime.compositionLocalOf { 360.dp }

/** True while a list scrolls: the widget shortcut fades so it never blocks what is under it for long. */
object ListMotion { val moving = androidx.compose.runtime.mutableStateOf(false) }

/** One soft round of colour: an ellipse around `centre` that fades along a smooth curve to nothing at `rx` and `ry`. */
fun androidx.compose.ui.graphics.drawscope.DrawScope.softGlow(colour: Color, strength: Float, centre: Offset, rx: Float, ry: Float) {
    if (rx <= 0f || ry <= 0f) return
    // Stops along 1 - smoothstep, so there is no cone at the middle and no rim.
    val stops = Array(Se.Glow.Stops + 1) { i ->
        val r = i.toFloat() / Se.Glow.Stops
        r to colour.copy(alpha = strength * (1f - r * r * (3f - 2f * r)))
    }
    withTransform({ scale(1f, ry / rx, pivot = centre) }) {
        drawCircle(androidx.compose.ui.graphics.Brush.radialGradient(*stops, center = centre, radius = rx), radius = rx * Se.Glow.Drawn, center = centre)
    }
}

fun Modifier.accentGlow(strength: Float = 0.22f, on: Boolean? = null, colour: Color? = null): Modifier = this.drawBehind {
    if (!(on ?: Settings.gradients.value) || !Themes.now.gradients) return@drawBehind
    softGlow(colour ?: Se.Accent, strength, Offset(size.width / 2f, size.height * (1f - Se.Glow.Rise)), size.width * Se.Glow.Wide, size.height * Se.Glow.Rise)
}

val BarMotions = listOf("Aurora", "Orbit", "Waves", "Breathe")

/** A slow swing between 0 and 1. */
private fun wave(a: Float): Float = 0.5f + 0.5f * kotlin.math.sin(a)

/** What the fill shows at (`x`, `y`) (shares of its box) at `turn` (radians, a whole turn per cycle): into `out`, how much of the second colour and how strong, 0 to 1. */
private fun barField(motion: Int, x: Float, y: Float, turn: Float, out: FloatArray) {
    val pi = Math.PI.toFloat()
    val tau = 2f * pi
    when (motion) {
        1 -> {
            fun near(side: Float): Float {
                val dx = (x - 0.5f - side * Se.Glow.OrbitX * kotlin.math.cos(turn)) / Se.Glow.ReachX
                val dy = (y - 0.5f - side * Se.Glow.OrbitY * kotlin.math.sin(turn)) / Se.Glow.ReachY
                return kotlin.math.exp(-(dx * dx + dy * dy))
            }
            val a = near(1f)
            val b = near(-1f)
            out[0] = b / maxOf(a + b, Float.MIN_VALUE)
            out[1] = maxOf(a, b)
        }
        2 -> {
            out[0] = wave(tau * (1.1f * x + 0.15f * y) - 4f * turn)
            out[1] = wave(tau * (1.9f * x + 0.3f * y) - 7f * turn)
        }
        3 -> {
            val side = x * x * (3f - 2f * x)
            val swell = wave(5f * turn)
            out[0] = side
            out[1] = swell + (1f - 2f * swell) * side
        }
        else -> {
            out[0] = wave(tau * 0.8f * x + turn + 1.6f * kotlin.math.sin(pi * y + 2f * turn))
            out[1] = 0.65f * wave(tau * (1.3f * x + 0.25f * y) - 3f * turn) + 0.35f * wave(tau * (0.7f * x - 0.3f * y) + 5f * turn)
        }
    }
}

/** The grid the fill is drawn with: its corners, their colours and the triangles between them. */
private class FillMesh {
    val cols = Se.Glow.Cols
    val rows = Se.Glow.Rows
    val verts = FloatArray((cols + 1) * (rows + 1) * 2)
    // (As long as `verts`: some versions of Android check for that.)
    val colours = IntArray(verts.size)
    val indices = ShortArray(cols * rows * 6).also { into ->
        var n = 0
        for (row in 0 until rows) for (col in 0 until cols) {
            val at = row * (cols + 1) + col
            val below = at + cols + 1
            for (i in intArrayOf(at, at + 1, below + 1, at, below + 1, below)) into[n++] = i.toShort()
        }
    }
    val paint = android.graphics.Paint().apply { color = android.graphics.Color.WHITE }
    private val here = FloatArray(2)

    fun colour(motion: Int, first: Color, second: Color, turn: Float, width: Float, height: Float, strong: Float) {
        var n = 0
        for (row in 0..rows) for (col in 0..cols) {
            val x = col.toFloat() / cols
            val y = row.toFloat() / rows
            barField(motion, x, y, turn, here)
            val mix = here[0].coerceIn(0f, 1f)
            val strength = here[1].coerceIn(0f, 1f)
            val r = first.red + (second.red - first.red) * mix
            val g = first.green + (second.green - first.green) * mix
            val b = first.blue + (second.blue - first.blue) * mix
            val alpha = fillAlpha(Color(r, g, b), strength, strong)
            verts[n * 2] = x * width
            verts[n * 2 + 1] = y * height
            colours[n] = Color(r, g, b, alpha).toArgb()
            n++
        }
    }
}

/**
 * What lies under `want` (words or a glyph on the player bar's colour) at its hardest, over `theme`'s floating surface: the fill
 * at its strongest, the flat wash without gradients, the surface alone with the glow off. `held` keeps the words readable on it.
 */
@Composable
fun underBar(want: Color, look: ColourChoices = Settings.colour(), theme: Pal = Themes.now, strong: Float = 1f): Color = when {
    !look.barGlow -> theme.overlay
    !theme.gradients -> mix(theme.overlay, Se.Accent, Se.Tint.Current)
    else -> hardestFill(want, theme.overlay, Se.Accent, secondColour(Se.Accent), strong * look.strength / 100f)
}

@Composable
fun Modifier.playerFill(turning: Boolean, look: ColourChoices = Settings.colour(), theme: Pal = Themes.now, strong: Float = 1f): Modifier {
    if (!look.barGlow) return this
    // A theme without gradients has a quiet wash of the accent on its bar.
    if (!theme.gradients) return this.background(Se.Accent.copy(alpha = Se.Tint.Current))
    var turn by remember { androidx.compose.runtime.mutableFloatStateOf(Se.Glow.StillAt) }
    val moving = turning && look.moving
    val covered = LocalCovered.current
    LaunchedEffect(moving) {
        // It goes on from where it stood, one full cycle after another.
        var last = 0L
        if (moving) drifts(Se.Motion.Beat, covered) { now ->
            if (last != 0L) turn = (turn + (now - last) / 1e6f / Se.Glow.TurnMs) % 1f
            last = now
        }
    }
    val accent = Se.Accent
    val second = secondColour(accent)
    val motion = look.motion
    val mesh = remember { FillMesh() }
    val strength = strong * look.strength / 100f
    return this.keptDrawing(key = { listOf(motion, accent, second, turn, strength) }) {
        mesh.colour(motion, accent, second, turn * 2f * Math.PI.toFloat(), size.width, size.height, strength)
        drawIntoCanvas {
            it.nativeCanvas.drawVertices(android.graphics.Canvas.VertexMode.TRIANGLES, mesh.verts.size, mesh.verts, 0, null, 0, mesh.colours, 0, mesh.indices, 0, mesh.indices.size, mesh.paint)
        }
    }
}

@Composable
fun linksOn(): Boolean = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp >= 600

@Composable
fun Link(words: String, style: TextStyle = Se.Caption, onClick: (() -> Unit)?, modifier: Modifier = Modifier) {
    if (onClick == null || !linksOn()) { Text(words, style = style, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = modifier); return }
    val interaction = androidx.compose.runtime.remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    Text(words, style = style.copy(color = if (pressed) LocalInk.current ?: Se.Primary else style.color), maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
        modifier = modifier.clickable(interactionSource = interaction, indication = null, onClick = onClick))
}

/** A line of names separated by dots, each its own link (or plain text when it has no page). `mark` follows the first name. */
@Composable
fun LinkLine(parts: List<Pair<String, (() -> Unit)?>>, style: TextStyle = Se.Caption, mark: (@Composable () -> Unit)? = null) {
    androidx.compose.foundation.layout.Row(verticalAlignment = Alignment.CenterVertically) {
        parts.forEachIndexed { i, (words, go) ->
            if (i > 0) Text(" · ", style = style, maxLines = 1)
            Link(words, style, go, Modifier.weight(1f, fill = false))
            if (i == 0 && mark != null) Box(Modifier.padding(start = Se.xs)) { mark() }
        }
        if (parts.isEmpty()) mark?.invoke()
    }
}

/** A row's name, with the mark after it where the row has no second line to carry it. */
@Composable
fun NameLine(name: String, style: TextStyle, mark: (@Composable () -> Unit)?) {
    androidx.compose.foundation.layout.Row(verticalAlignment = Alignment.CenterVertically) {
        Text(name, style = style, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
        if (mark != null) Box(Modifier.padding(start = Se.xs)) { mark() }
    }
}

/** Is a server's library there to tell the phone's own music apart from? */
val LocalHasServer = androidx.compose.runtime.compositionLocalOf { false }

/** Does this song, album, artist or playlist carry the LOCAL label here? */
@Composable
fun labelled(id: String?): Boolean = id != null && showsLocal(id, LocalHasServer.current, Settings.localLabel.value)

@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun LocalTag(modifier: Modifier = Modifier, onClick: () -> Unit) {
    Text(tr("LOCAL"), style = Se.Caption.copy(color = Se.Primary), maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = modifier.background(Se.Base.copy(alpha = Se.Tint.Tag), Se.Soft).localTouch(onClick).padding(horizontal = Se.xs))
}

/** The label in a row: the tag, or on a narrow page the folder icon in its place. */
@Composable
fun LocalMark(onClick: () -> Unit) {
    if (LocalPageW.current >= Bp.Compact) { LocalTag(onClick = onClick); return }
    // The icon is taller than a line of small words: it takes that line's height only, so a marked row sits like its neighbours.
    val line = with(androidx.compose.ui.platform.LocalDensity.current) { Se.Caption.fontSize.toDp() }
    Box(Modifier.height(line), contentAlignment = Alignment.Center) {
        Icon(Ph.FOLDER_OPEN, Se.Secondary, 16.dp, Modifier.wrapContentHeight(unbounded = true).localTouch(onClick).semantics { contentDescription = tr("On this phone") })
    }
}

@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
private fun Modifier.localTouch(onClick: () -> Unit): Modifier = combinedClickable(onClick = onClick, onLongClick = { Say.it(tr("On this phone")) })

/** What a kept album, playlist or song is doing: not kept, waiting for Wi-Fi, arriving, or on the phone. */
enum class KeepState { None, Waiting, Loading, Kept }

@Composable
fun KeepRing(state: KeepState, fraction: Float, modifier: Modifier = Modifier) {
    // Without movement the ring shows how far it is and stands still.
    val turn = if (motionOn()) {
        androidx.compose.animation.core.rememberInfiniteTransition(label = "keep").animateFloat(
            0f, 360f, androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween(Se.Motion.Turn, easing = androidx.compose.animation.core.LinearEasing)), label = "turn",
        ).value
    } else 0f
    val shown by androidx.compose.animation.core.animateFloatAsState(fraction.coerceIn(0f, 1f), seTween(Se.Motion.State, androidx.compose.animation.core.FastOutSlowInEasing), label = "fraction")
    Box(modifier.size(Se.xl), contentAlignment = Alignment.Center) {
        androidx.compose.foundation.Canvas(Modifier.fillMaxSize()) {
            val stroke = Se.Size.Rail.toPx()
            val inset = stroke / 2
            val area = Size(size.width - stroke, size.height - stroke)
            val corner = Offset(inset, inset)
            when (state) {
                KeepState.Kept -> drawCircle(Se.Accent)
                KeepState.Loading -> {
                    drawArc(Se.Track, 0f, 360f, false, corner, area, style = androidx.compose.ui.graphics.drawscope.Stroke(stroke))
                    // At least a short arc, so a song that has not finished still shows the turning.
                    drawArc(Se.Accent, turn - 90f, (shown.coerceAtLeast(0.12f)) * 360f, false, corner, area, style = androidx.compose.ui.graphics.drawscope.Stroke(stroke, cap = androidx.compose.ui.graphics.StrokeCap.Round))
                }
                KeepState.Waiting -> drawArc(Se.Muted, 0f, 360f, false, corner, area, style = androidx.compose.ui.graphics.drawscope.Stroke(stroke, pathEffect = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(stroke * 2, stroke * 2))))
                KeepState.None -> drawArc(Se.Strong, 0f, 360f, false, corner, area, style = androidx.compose.ui.graphics.drawscope.Stroke(stroke))
            }
        }
        when (state) {
            KeepState.Kept -> Icon(Ph.CHECK, Se.Base, 16.dp)
            KeepState.Loading -> Icon(Ph.DOWNLOAD, Se.Accent, 16.dp)
            KeepState.Waiting -> Icon(Ph.DOWNLOAD, Se.Muted, 16.dp)
            KeepState.None -> Icon(Ph.DOWNLOAD, Se.Secondary, 16.dp)
        }
    }
}

fun Modifier.shimmer(): Modifier = composed {
    // Without movement it is the plain grey tile, and no frames are asked for.
    if (!motionOn()) return@composed this.background(Se.Field)
    // What comes at once (a picture kept on the phone) never starts it, and all the tiles of a page move on the same frames.
    var now by remember { androidx.compose.runtime.mutableLongStateOf(-1L) }
    LaunchedEffect(Unit) {
        kotlinx.coroutines.delay(Se.Motion.WaitAfter)
        beats(Se.Motion.QuickBeat) { now = it / 1_000_000L }
    }
    val dots = androidx.compose.runtime.remember { DotBuffer() }
    this.ownSheet().drawBehind {
        val w = size.width.coerceAtLeast(1f)
        drawRect(Se.Field)
        if (now < 0L) return@drawBehind
        if (size.minDimension >= Se.Dots.MinTile.toPx()) {
            drawDotWave(dots, (now % Se.Motion.DotWave) / Se.Motion.DotWave.toFloat())
            return@drawBehind
        }
        val x = ((now % Se.Motion.Shimmer) / Se.Motion.Shimmer.toFloat() * 2f - 1f) * w
        drawRect(androidx.compose.ui.graphics.Brush.horizontalGradient(listOf(Se.Field, Se.Sheen, Se.Field), startX = x, endX = x + w))
    }
}

/** The corners of a cover or other picture `side` wide: the theme's, and a little more on a large one so that it shows. */
fun coverShape(side: Dp): androidx.compose.foundation.shape.RoundedCornerShape {
    val soft = Themes.now.soft
    return androidx.compose.foundation.shape.RoundedCornerShape(if (soft > 0.dp && side >= Se.Size.CoverLarge) soft + Se.xxs else soft)
}

/** A song, album or artist row that is still on its way: the cover and two lines. */
@Composable
fun SkeletonRow(modifier: Modifier = Modifier, height: Dp = Se.Size.SongRow) {
    androidx.compose.foundation.layout.Row(modifier.fillMaxWidth().height(height).padding(horizontal = Se.m), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(48.dp).clip(Se.Soft).shimmer())
        androidx.compose.foundation.layout.Column(Modifier.padding(start = Se.s), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
            Box(Modifier.fillMaxWidth(0.5f).height(14.dp).shimmer())
            Box(Modifier.fillMaxWidth(0.3f).height(11.dp).shimmer())
        }
    }
}

/** A row of tiles that are still on their way. */
@Composable
fun SkeletonTiles(width: Dp, count: Int = 4, inset: Boolean = true) {
    androidx.compose.foundation.layout.Row(Modifier.padding(horizontal = if (inset) Se.m else 0.dp), horizontalArrangement = Arrangement.spacedBy(Se.s)) {
        repeat(count) {
            androidx.compose.foundation.layout.Column(Modifier.width(width)) {
                Box(Modifier.size(width).clip(coverShape(width)).shimmer())
                Spacer(Modifier.height(Se.xs))
                Box(Modifier.width(width * 0.7f).height(14.dp).shimmer())
                Spacer(Modifier.height(Se.xxs))
                Box(Modifier.width(width * 0.45f).height(11.dp).shimmer())
            }
        }
    }
}

/** A setting with a choice of a few: its name, and the current choice as a button that opens the menu (the desktop's drop-down). */
@Composable
fun PickRow(title: String, current: String, options: List<Pair<String, String>>, enabled: Boolean = true, detail: String? = null, onPick: (String) -> Unit) {
    androidx.compose.foundation.layout.Row(Modifier.fillMaxWidth().rowRoom().heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically) {
        // What it is stands right under its name, as on a switch's row.
        androidx.compose.foundation.layout.Column(Modifier.weight(1f).padding(end = Se.s)) {
            Text(title, style = Se.Body.copy(color = if (enabled) Se.Primary else Se.Disabled))
            if (detail != null) Text(detail, style = Se.Caption)
        }
        PickBox(current, options, enabled = enabled, onPick = onPick)
    }
}

/** The drop-down: the current choice in a box that opens the menu. `fill`: a form's, as wide and high as its text fields, its
 *  words on their line, the caret at its end, and long words take another line. */
@Composable
fun PickBox(current: String, options: List<Pair<String, String>>, enabled: Boolean = true, fill: Boolean = false, onPick: (String) -> Unit) {
    var open by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }
    val width = if (fill) Modifier.fillMaxWidth() else Modifier
    Box(width) {
        // The box of a row is drawn 40 dp high; what takes the finger is a full target.
        val source = androidx.compose.runtime.remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
        val face = buttonLook(primary = false, on = false, enabled = enabled)
        Box(width.heightIn(min = Se.Target).clickable(source, indication = null, enabled = enabled) { open = true }, contentAlignment = Alignment.Center) {
            androidx.compose.foundation.layout.Row(
                width.gives(source, enabled).heightIn(min = if (fill) Se.Target else Se.Target - Se.xs)
                    .buttonFace(face.fill, face.edge)
                    .indication(source, androidx.compose.foundation.LocalIndication.current)
                    .padding(start = if (fill) Se.s + Se.xs else Se.m, end = Se.m, top = if (fill) Se.xs else 0.dp, bottom = if (fill) Se.xs else 0.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(current, style = Se.Body.copy(color = if (enabled) Se.Primary else Se.Disabled), maxLines = if (fill) 3 else 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = if (fill) Modifier.weight(1f) else Modifier)
                Spacer(Modifier.width(Se.xs))
                Icon(Ph.CARET_DOWN, if (enabled) Se.Secondary else Se.Disabled, Se.Size.IconS)
            }
        }
        SeMenu(open, { open = false }) {
            options.forEach { (code, label) -> androidx.compose.material3.DropdownMenuItem(text = { Text(label, style = Se.Body.copy(color = if (label == current) Se.Accent else Se.Primary)) }, onClick = { open = false; onPick(code) }) }
        }
    }
}

/** The languages the app has, each by its own name ("" = the phone's own). */
fun languageChoices(): List<Pair<String, String>> = listOf("" to tr("Phone's language"), "en" to "English", "tr" to "Türkçe", "es" to "Español")
