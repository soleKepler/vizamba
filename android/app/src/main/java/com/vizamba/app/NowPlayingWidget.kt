package com.vizamba.app

import androidx.compose.ui.graphics.toArgb
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.drawable.BitmapDrawable
import android.net.Uri
import android.view.View
import android.widget.RemoteViews
import coil.Coil
import coil.request.ImageRequest
import coil.request.SuccessResult
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import org.json.JSONArray

class NowPlayingWidget : VizambaWidget(Widgets.Kind.Now)
class QuickPlayWidget : VizambaWidget(Widgets.Kind.Quick)
class EqualizerWidget : VizambaWidget(Widgets.Kind.Eq)
class VisualizerWidget : VizambaWidget(Widgets.Kind.Viz)
class PartyWidget : VizambaWidget(Widgets.Kind.Party)

abstract class VizambaWidget(private val kind: Widgets.Kind) : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = Widgets.update(context, kind)
    // A widget that is made bigger or smaller changes what it shows (the cover appears when there is room).
    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, newOptions: android.os.Bundle) = Widgets.update(context, kind)
}

/**
 * What every widget draws. The look is the app's: the black of `bg.raised`, the cover's accent for the play button and the line along
 * the bottom, the same light Phosphor glyphs. A widget is drawn again when what it shows changes (the song, the accent, the equalizer,
 * the party) and, for the visualizer, twice a second while music plays.
 */
object Widgets {
    enum class Kind(val provider: Class<*>) {
        Now(NowPlayingWidget::class.java), Quick(QuickPlayWidget::class.java), Eq(EqualizerWidget::class.java), Viz(VisualizerWidget::class.java), Party(PartyWidget::class.java)
    }

    /** The song in the queue (null = nothing queued, and the widget offers to start something). */
    data class Now(val title: String, val artist: String, val playing: Boolean, val coverId: String?)

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @Volatile var accent = VizambaPal.accent.toArgb()
    @Volatile private var now: Now? = null
    private var cover: Pair<String, Bitmap>? = null
    private var vizWasPlaying = false
    private val lastPartyDraw = java.util.concurrent.atomic.AtomicLong(0)
    private val PRIMARY = VizambaPal.primary.toArgb()

    fun setNow(context: Context, value: Now?) {
        if (value == now) return
        now = value
        update(context, Kind.Now)
    }

    fun setAccent(context: Context, argb: Int) {
        if (argb == accent) return
        accent = argb
        Kind.values().forEach { update(context, it) }
    }

    /** Called twice a second by the player: the visualizer widget moves while music plays (and once more when it stops). */
    fun tick(context: Context, playing: Boolean) {
        if (!playing && !vizWasPlaying) return
        vizWasPlaying = playing
        update(context, Kind.Viz)
    }

    /** The party and who is listening changed; drawn at most every ten seconds. */
    fun partyChanged(context: Context) {
        val t = System.currentTimeMillis()
        if (t - lastPartyDraw.get() < 10_000) return
        lastPartyDraw.set(t)
        update(context, Kind.Party)
    }

    fun update(context: Context, kind: Kind) {
        val app = context.applicationContext
        if (ids(app, kind).isEmpty()) return
        scope.launch { runCatching { draw(app, kind) } }
    }

    private fun ids(context: Context, kind: Kind): IntArray = AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, kind.provider))

    /** What a button of a widget does (see `WidgetActions`). */
    fun pending(context: Context, what: String): PendingIntent =
        PendingIntent.getBroadcast(context, what.hashCode(), Intent(context, WidgetActionReceiver::class.java).setAction(WidgetActionReceiver.ACTION).putExtra("do", what).setData(Uri.parse("vizamba://widget/$what")), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    /** A tap on the widget itself opens the app (on `page` when given). */
    fun open(context: Context, page: String? = null): PendingIntent =
        PendingIntent.getActivity(context, ("open" + page).hashCode(), Intent(context, MainActivity::class.java).putExtra("open", page).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    private fun size(manager: AppWidgetManager, id: Int): Pair<Int, Int> {
        val o = manager.getAppWidgetOptions(id)
        return o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250) to o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 56)
    }

    private fun RemoteViews.tint(id: Int, color: Int) = setInt(id, "setColorFilter", color)

    private fun draw(context: Context, kind: Kind) {
        if (kind == Kind.Eq) Settings.load(context)
        val manager = AppWidgetManager.getInstance(context)
        for (id in ids(context, kind)) {
            val (w, h) = size(manager, id)
            val views = when (kind) {
                Kind.Now -> nowViews(context, w, h)
                Kind.Quick -> quickViews(context)
                Kind.Eq -> eqViews(context, w, h)
                Kind.Viz -> vizViews(context, w, h)
                Kind.Party -> partyViews(context)
            }
            views.setInt(R.id.widget_line, "setBackgroundColor", accent)
            manager.updateAppWidget(id, views)
        }
    }

    // ---- Now playing ----

    private fun nowViews(context: Context, w: Int, h: Int): RemoteViews {
        // The widget follows its size: tall ones stack the cover over the song and the buttons; wide ones put the cover beside them
        // when there is room (242 dp); narrow ones lose the cover, then previous and next.
        val tall = h >= 110
        val views = RemoteViews(context.packageName, if (tall) R.layout.widget_now_playing_tall else R.layout.widget_now_playing)
        val n = now
        views.setTextViewText(R.id.widget_title, n?.title ?: "Vizamba")
        views.setTextViewText(R.id.widget_artist, n?.artist ?: tr("Pick something to play"))
        if (n != null) {
            views.setImageViewResource(R.id.widget_prev, R.drawable.ic_widget_prev)
            views.setImageViewResource(R.id.widget_play, if (n.playing) R.drawable.ic_widget_pause else R.drawable.ic_widget_play)
            views.setImageViewResource(R.id.widget_next, R.drawable.ic_widget_next)
            views.setOnClickPendingIntent(R.id.widget_prev, pending(context, "prev"))
            views.setOnClickPendingIntent(R.id.widget_play, pending(context, "playpause"))
            views.setOnClickPendingIntent(R.id.widget_next, pending(context, "next"))
            views.setContentDescription(R.id.widget_prev, tr("Previous")); views.setContentDescription(R.id.widget_play, if (n.playing) tr("Pause") else tr("Play")); views.setContentDescription(R.id.widget_next, tr("Next"))
            views.tint(R.id.widget_prev, PRIMARY); views.tint(R.id.widget_play, accent); views.tint(R.id.widget_next, PRIMARY)
        } else {
            // Nothing queued: a random album, a shuffle of everything, the liked songs.
            views.setImageViewResource(R.id.widget_prev, R.drawable.ic_widget_dice)
            views.setImageViewResource(R.id.widget_play, R.drawable.ic_widget_shuffle)
            views.setImageViewResource(R.id.widget_next, R.drawable.ic_widget_star)
            views.setOnClickPendingIntent(R.id.widget_prev, pending(context, "dice"))
            views.setOnClickPendingIntent(R.id.widget_play, pending(context, "shuffle"))
            views.setOnClickPendingIntent(R.id.widget_next, pending(context, "liked"))
            views.setContentDescription(R.id.widget_prev, tr("Surprise me")); views.setContentDescription(R.id.widget_play, tr("Shuffle all songs")); views.setContentDescription(R.id.widget_next, tr("Play liked songs"))
            views.tint(R.id.widget_prev, PRIMARY); views.tint(R.id.widget_play, accent); views.tint(R.id.widget_next, PRIMARY)
        }
        val showCover = tall || w >= 242
        if (showCover) {
            val bitmap = n?.coverId?.let { coverBitmap(context, it) }
            if (bitmap != null) views.setImageViewBitmap(R.id.widget_cover, bitmap) else views.setImageViewResource(R.id.widget_cover, R.drawable.logo_symbol)
        }
        views.setViewVisibility(R.id.widget_cover, if (showCover) View.VISIBLE else View.GONE)
        if (!tall && w < 182) { views.setViewVisibility(R.id.widget_prev, View.GONE); views.setViewVisibility(R.id.widget_next, View.GONE) }
        val open = open(context)
        views.setOnClickPendingIntent(R.id.widget_title, open); views.setOnClickPendingIntent(R.id.widget_artist, open); views.setOnClickPendingIntent(R.id.widget_cover, open)
        return views
    }

    private fun coverBitmap(context: Context, id: String): Bitmap? {
        cover?.let { if (it.first == id) return it.second }
        // The same cache keys as the app's own covers, so a picture it already has is found without asking the server.
        val key = "cover:$id:256"
        val request = ImageRequest.Builder(context).data(CoverRef(id, 256)).size(256).memoryCacheKey(key).diskCacheKey(key).allowHardware(false).build()
        val bitmap = ((kotlinx.coroutines.runBlocking { Coil.imageLoader(context).execute(request) } as? SuccessResult)?.drawable as? BitmapDrawable)?.bitmap ?: return null
        cover = id to bitmap
        return bitmap
    }

    // ---- Quick play ----

    private fun quickViews(context: Context): RemoteViews {
        val v = RemoteViews(context.packageName, R.layout.widget_quick)
        v.setTextViewText(R.id.quick_dice_l, tr("Surprise me")); v.setTextViewText(R.id.quick_shuffle_l, tr("Shuffle")); v.setTextViewText(R.id.quick_liked_l, tr("Liked"))
        v.setOnClickPendingIntent(R.id.quick_dice, pending(context, "dice")); v.setOnClickPendingIntent(R.id.quick_shuffle, pending(context, "shuffle")); v.setOnClickPendingIntent(R.id.quick_liked, pending(context, "liked"))
        v.setContentDescription(R.id.quick_dice, tr("Surprise me")); v.setContentDescription(R.id.quick_shuffle, tr("Shuffle all songs")); v.setContentDescription(R.id.quick_liked, tr("Liked songs"))
        v.tint(R.id.quick_dice, PRIMARY); v.tint(R.id.quick_shuffle, accent); v.tint(R.id.quick_liked, PRIMARY)
        return v
    }

    // ---- Equalizer ----

    fun presets(): List<Pair<String, List<Float>>> = runCatching {
        JSONArray(Native.query("eqPresets", "", 0, 0)).let { a -> List(a.length()) { i -> a.getJSONObject(i).let { o -> o.getString("name") to o.getJSONArray("gains").let { g -> List(g.length()) { g.getDouble(it).toFloat() } } } } }
    }.getOrDefault(emptyList())

    private fun px(context: Context, dp: Int) = (dp * context.resources.displayMetrics.density).toInt()

    private fun eqViews(context: Context, w: Int, h: Int): RemoteViews {
        val v = RemoteViews(context.packageName, R.layout.widget_eq)
        val on = Settings.eqOn.value
        val bars = Bitmap.createBitmap(px(context, (w - 2 * Se.s.value.toInt()).coerceIn(80, 400)), px(context, (h - 70).coerceIn(40, 300)), Bitmap.Config.ARGB_8888)
        val c = Canvas(bars)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        val slot = bars.width / 10f
        val mid = bars.height / 2f
        // The curve: ten bars, up or down from the middle line by the gain (±12 dB).
        paint.color = VizambaPal.line.toArgb()
        c.drawRect(0f, mid - 1f, bars.width.toFloat(), mid + 1f, paint)
        paint.color = if (on) accent else VizambaPal.track.toArgb()
        for (i in 0 until 10) {
            val g = Settings.eqGains[i].coerceIn(-12f, 12f) / 12f
            val top = if (g >= 0) mid - g * (mid - 2f) else mid
            val bottom = if (g >= 0) mid else mid - g * (mid - 2f)
            c.drawRect(RectF(i * slot + slot * 0.2f, top - 2f, (i + 1) * slot - slot * 0.2f, bottom + 2f), paint)
        }
        v.setImageViewBitmap(R.id.eq_graph, bars)
        v.setTextViewText(R.id.eq_name, if (on) tr(Settings.eqPreset.value) else tr("Equalizer off"))
        v.setOnClickPendingIntent(R.id.eq_prev, pending(context, "eqPrev")); v.setOnClickPendingIntent(R.id.eq_next, pending(context, "eqNext")); v.setOnClickPendingIntent(R.id.eq_power, pending(context, "eqToggle"))
        v.setContentDescription(R.id.eq_prev, tr("Previous preset")); v.setContentDescription(R.id.eq_next, tr("Next preset")); v.setContentDescription(R.id.eq_power, tr("Equalizer on or off"))
        v.tint(R.id.eq_prev, PRIMARY); v.tint(R.id.eq_next, PRIMARY); v.tint(R.id.eq_power, if (on) accent else VizambaPal.secondary.toArgb())
        v.setOnClickPendingIntent(R.id.eq_graph, open(context, "equalizer"))
        return v
    }

    // ---- Visualizer ----

    private fun vizViews(context: Context, w: Int, h: Int): RemoteViews {
        val v = RemoteViews(context.packageName, R.layout.widget_viz)
        val data = runCatching { Native.visualizer(0) }.getOrDefault(FloatArray(0))
        val bitmap = Bitmap.createBitmap(px(context, (w - 2 * Se.s.value.toInt()).coerceIn(80, 400)), px(context, (h - 2 * Se.s.value.toInt()).coerceIn(40, 300)), Bitmap.Config.ARGB_8888)
        val c = Canvas(bitmap)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = accent }
        val n = 40
        val slot = bitmap.width / n.toFloat()
        for (i in 0 until n) {
            val level = (data.getOrElse(i) { 0f }).coerceIn(0f, 1f)
            val top = bitmap.height - (bitmap.height * level).coerceAtLeast(3f)
            c.drawRect(RectF(i * slot + slot * 0.18f, top, (i + 1) * slot - slot * 0.18f, bitmap.height.toFloat()), paint)
        }
        v.setImageViewBitmap(R.id.viz_graph, bitmap)
        v.setOnClickPendingIntent(R.id.widget_root, open(context))
        return v
    }

    // ---- Party ----

    private fun partyViews(context: Context): RemoteViews {
        val v = RemoteViews(context.packageName, R.layout.widget_party)
        val prefs = context.getSharedPreferences("widgets", Context.MODE_PRIVATE)
        val lines: List<String> = if (Activity.connected.value) {
            val party = Activity.party.value
            val title = when {
                party != null -> trf("{0} in the party", party.members.size)
                Activity.listeners.isNotEmpty() -> trf("{0} listening now", Activity.listeners.size)
                else -> tr("Nobody is listening")
            }
            val rows = if (party != null) listOf(trf("DJ: {0}", party.leader)) + party.members.filter { it != party.leader } else Activity.listeners.map { if (it.title.isNotEmpty()) "${it.user} · ${it.title}" else it.user }
            (listOf(title) + rows.take(3)).also { prefs.edit().putString("party", it.joinToString("\n")).apply() }
        } else {
            (prefs.getString("party", null)?.split('\n') ?: listOf(tr("Not connected"), tr("Open the app to connect to the Activity service")))
        }
        v.setTextViewText(R.id.party_label, tr("Party").upper())
        v.setTextColor(R.id.party_label, accent)
        v.setTextViewText(R.id.party_title, lines.getOrElse(0) { "" })
        listOf(R.id.party_l1, R.id.party_l2, R.id.party_l3).forEachIndexed { i, id -> v.setTextViewText(id, lines.getOrElse(i + 1) { "" }) }
        v.setContentDescription(R.id.party_refresh, tr("Refresh"))
        v.setOnClickPendingIntent(R.id.party_refresh, pending(context, "partyRefresh")); v.tint(R.id.party_refresh, PRIMARY)
        v.setOnClickPendingIntent(R.id.widget_root, open(context, "party"))
        return v
    }
}
