package nudgeling

import android.view.Surface

/**
 * The figure in Rust (`daemon/crates/nudgeling-mobile/src/android.rs`). Everything has to be called from the
 * thread that draws, see [Drawing]; only [play] and [hear] belong to those of [Sound].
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

    /**
     * `pair` ([text]: the code, on a second line the address), `unpair`, `come`, `go`, `say` ([text]), `hush` or
     * `microphone` (`on`, `echo` if the phone does not hear itself, or `off`).
     */
    @JvmStatic external fun home(what: String, text: String): Boolean

    /** Fills [samples] with what is said next; [waitingMs]: how long until it is heard. False: silence. */
    @JvmStatic external fun play(samples: ShortArray, rate: Int, waitingMs: Int): Boolean

    /** The microphone heard the first [count] of [samples], 16000 a second. */
    @JvmStatic external fun hear(samples: ShortArray, count: Int)

    /** JSON, see [News]. */
    @JvmStatic external fun news(): String?

    /** What has to be kept, if it changed. */
    @JvmStatic external fun takeSaved(): String?

    /** Pictures per second; longest pause (ms); work per picture (ms); late pictures. */
    @JvmStatic external fun report(): String
}
