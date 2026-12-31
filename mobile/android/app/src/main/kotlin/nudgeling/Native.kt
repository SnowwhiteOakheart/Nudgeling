package nudgeling

import android.view.Surface

/**
 * The figure in Rust (`daemon/crates/nudgeling-mobile/src/android.rs`). Everything has to be called from the
 * thread that draws, see [Drawing].
 */
internal object Native {
    init {
        System.loadLibrary("nudgeling_mobile")
    }

    @JvmStatic external fun open(figure: ByteArray, width: Int, height: Int, isLean: Boolean)
    @JvmStatic external fun close()
    @JvmStatic external fun attach(surface: Surface, width: Int, height: Int)
    @JvmStatic external fun detach()
    @JvmStatic external fun frame()
    @JvmStatic external fun touch(action: Int, x: Float, y: Float)
    @JvmStatic external fun showPod(isPod: Boolean, flipsX: Boolean, flipsY: Boolean)
    @JvmStatic external fun play(gesture: String): Boolean

    /** Pictures per second; longest pause (ms); work per picture (ms); late pictures. */
    @JvmStatic external fun report(): String
}
