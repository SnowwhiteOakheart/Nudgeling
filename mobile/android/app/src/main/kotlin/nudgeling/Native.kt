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

    /** [saved]: from [takeSaved]. True: it could not be read, the figure starts afresh. */
    @JvmStatic external fun open(
        figure: ByteArray,
        file: String,
        saved: String?,
        language: String,
        /** Private to the app: what is known of the computer. */
        folder: String,
        /** Name of the phone, for the computer. */
        device: String,
        width: Int,
        height: Int,
        isLean: Boolean,
    ): Boolean

    @JvmStatic external fun close()
    @JvmStatic external fun attach(surface: Surface, width: Int, height: Int)
    @JvmStatic external fun detach()
    @JvmStatic external fun frame()
    @JvmStatic external fun touch(action: Int, x: Float, y: Float)
    @JvmStatic external fun showPod(isPod: Boolean, flipsX: Boolean, flipsY: Boolean)

    /** `apple`, `cake`, `onigiri`, `tea`, `bed`, `wake` or `dance`. */
    @JvmStatic external fun act(what: String): Boolean

    /** `pair` ([text]: the code, on a second line the address), `unpair`, `come`, `go` or `say` ([text]). */
    @JvmStatic external fun home(what: String, text: String): Boolean

    /** JSON, see [News]. */
    @JvmStatic external fun news(): String?

    /** What has to be kept, if it changed. */
    @JvmStatic external fun takeSaved(): String?

    /** Pictures per second; longest pause (ms); work per picture (ms); late pictures. */
    @JvmStatic external fun report(): String
}
