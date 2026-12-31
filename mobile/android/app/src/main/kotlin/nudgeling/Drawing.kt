package nudgeling

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.os.Debug
import android.os.Handler
import android.os.HandlerThread
import android.os.PowerManager
import android.os.Process
import android.util.Log
import android.view.Choreographer
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.concurrent.CountDownLatch

private const val REPORT_EVERY_MS = 2000L
private const val NEWS_EVERY_MS = 500L
private const val SAVE_EVERY_MS = 5000L
private const val FIGURE = "snowwhite_oakheart.vrm"

/** Gives up after so many failures in a row. */
private const val TRIES = 5

/** The thread that draws, and the surface it draws on. */
internal class Drawing(private val context: Context) : SurfaceHolder.Callback {
    private val thread = HandlerThread("figure", Process.THREAD_PRIORITY_DISPLAY).apply { start() }
    private val handler = Handler(thread.looper)
    private val store = Store(context)
    private val sound = Sound(context)
    private val power = context.getSystemService(PowerManager::class.java)

    // Only on the drawing thread.
    private var isOpen = false
    private var isAttached = false
    private var failures = 0

    var isReady by mutableStateOf(false)
        private set
    var problem by mutableStateOf<String?>(null)
        private set
    var report by mutableStateOf("")
        private set
    var news by mutableStateOf<News?>(null)
        private set

    private val onFrame = object : Choreographer.FrameCallback {
        override fun doFrame(time: Long) {
            if (!isAttached) return
            Choreographer.getInstance().postFrameCallback(this)
            attempt { Native.frame() }
        }
    }

    private val onReport = object : Runnable {
        override fun run() {
            if (!isAttached) return
            report = measured()
            Log.i("nudgeling", "measured: ${report.replace('\n', ' ')}")
            handler.postDelayed(this, REPORT_EVERY_MS)
        }
    }

    private val onNews = object : Runnable {
        override fun run() {
            if (!isAttached) return
            tells()
            handler.postDelayed(this, NEWS_EVERY_MS)
        }
    }

    private val onSave = object : Runnable {
        override fun run() {
            if (!isAttached) return
            keep()
            handler.postDelayed(this, SAVE_EVERY_MS)
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    fun view(): SurfaceView = SurfaceView(context).also { view ->
        view.holder.addCallback(this)
        view.setOnTouchListener { _, event ->
            val action = when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> 0
                MotionEvent.ACTION_MOVE -> 1
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> 2
                else -> return@setOnTouchListener true
            }
            val (x, y) = event.x to event.y
            handler.post { Native.touch(action, x, y) }
            true
        }
    }

    fun act(what: String) {
        handler.post { Native.act(what) }
    }

    /** See [Native.home]. */
    fun home(what: String, text: String = "") {
        handler.post {
            Native.home(what, text)
            tells()
        }
    }

    private fun tells() {
        val now = Native.news()?.let(News::of) ?: return
        sound.records(isAttached && now.home.isListening)
        news = now
    }

    /** Waits until everything is written: the system may end the app right after. */
    fun save() = andWait { keep() }

    fun showPod(isPod: Boolean, flipsX: Boolean, flipsY: Boolean) {
        handler.post { Native.showPod(isPod, flipsX, flipsY) }
    }

    fun close() {
        handler.post {
            isAttached = false
            sound.rests()
            keep()
            Native.close()
        }
        thread.quitSafely()
    }

    override fun surfaceCreated(holder: SurfaceHolder) = Unit

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        handler.post {
            attempt {
                if (!isOpen) {
                    val start = System.nanoTime()
                    val figure = context.assets.open(FIGURE).use { it.readBytes() }
                    val language = context.resources.configuration.locales[0].language
                    val hasLostState = Native.open(
                        figure, FIGURE, store.read(), language, context.filesDir.path, Build.MODEL, width, height, false,
                    )
                    if (hasLostState) store.putAside()
                    isOpen = true
                    Log.i("nudgeling", "figure read in ${(System.nanoTime() - start) / 1_000_000} ms")
                }
                Native.attach(holder.surface, width, height)
                if (!isAttached) {
                    isAttached = true
                    Choreographer.getInstance().postFrameCallback(onFrame)
                    handler.postDelayed(onReport, REPORT_EVERY_MS)
                    handler.postDelayed(onSave, SAVE_EVERY_MS)
                    handler.post(onNews)
                    sound.plays()
                }
                isReady = true
            }
        }
    }

    /** Afterwards nothing may draw there any more, so it waits. */
    override fun surfaceDestroyed(holder: SurfaceHolder) = andWait {
        isAttached = false
        listOf(onReport, onNews, onSave).forEach(handler::removeCallbacks)
        sound.rests()
        keep()
        Native.detach()
    }

    private fun keep() {
        Native.takeSaved()?.let(store::write)
    }

    private fun andWait(act: () -> Unit) {
        val done = CountDownLatch(1)
        val isPosted = handler.post {
            try {
                act()
            } finally {
                done.countDown()
            }
        }
        if (isPosted) done.await()
    }

    private fun attempt(act: () -> Unit) {
        try {
            act()
            failures = 0
        } catch (err: RuntimeException) {
            Log.e("nudgeling", "drawing failed", err)
            failures += 1
            if (failures >= TRIES || !isAttached) {
                isAttached = false
                problem = err.message
            }
        }
    }

    private fun measured(): String {
        val (perSecond, longest, work, late) = Native.report().split(';')
        val memory = Debug.MemoryInfo().also(Debug::getMemoryInfo)
        val graphics = memory.getMemoryStat("summary.graphics")?.toIntOrNull() ?: 0
        // Share of the way to throttling, 1.0 = there; not every device tells.
        val heat = power.getThermalHeadroom(0)
        return "$perSecond fps, longest $longest ms, late $late/120\n" +
            "work $work ms, memory ${memory.totalPss / 1024} MB (graphics ${graphics / 1024})\n" +
            "heat ${if (heat.isNaN()) "?" else "%.2f".format(heat)}, status ${power.currentThermalStatus}"
    }
}
