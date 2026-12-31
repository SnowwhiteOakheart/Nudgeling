package nudgeling

import android.annotation.SuppressLint
import android.content.Context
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

/** Gives up after so many failures in a row. */
private const val TRIES = 5

/** The thread that draws, and the surface it draws on. */
internal class Drawing(private val context: Context) : SurfaceHolder.Callback {
    private val thread = HandlerThread("figure", Process.THREAD_PRIORITY_DISPLAY).apply { start() }
    private val handler = Handler(thread.looper)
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

    fun play(gesture: String) {
        handler.post { Native.play(gesture) }
    }

    fun showPod(isPod: Boolean, flipsX: Boolean, flipsY: Boolean) {
        handler.post { Native.showPod(isPod, flipsX, flipsY) }
    }

    fun close() {
        handler.post {
            isAttached = false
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
                    val figure = context.assets.open("snowwhite_oakheart.vrm").use { it.readBytes() }
                    Native.open(figure, width, height, false)
                    isOpen = true
                    Log.i("nudgeling", "figure read in ${(System.nanoTime() - start) / 1_000_000} ms")
                }
                Native.attach(holder.surface, width, height)
                if (!isAttached) {
                    isAttached = true
                    Choreographer.getInstance().postFrameCallback(onFrame)
                    handler.postDelayed(onReport, REPORT_EVERY_MS)
                }
                isReady = true
            }
        }
    }

    /** Afterwards nothing may draw there any more, so it waits. */
    override fun surfaceDestroyed(holder: SurfaceHolder) {
        val done = CountDownLatch(1)
        handler.post {
            isAttached = false
            handler.removeCallbacks(onReport)
            Native.detach()
            done.countDown()
        }
        done.await()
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
