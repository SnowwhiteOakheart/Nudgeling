package nudgeling

import android.content.Context
import android.util.AtomicFile
import android.util.Log
import java.io.File
import java.io.IOException

/** Bond, needs and memories of the figure, in the private folder of the app. */
internal class Store(context: Context) {
    private val path = File(context.filesDir, "companion.json")
    private val file = AtomicFile(path)

    fun read(): String? = try {
        if (path.exists()) file.readFully().decodeToString() else null
    } catch (err: IOException) {
        Log.e("nudgeling", "cannot read the state", err)
        null
    }

    /** The old state stays whole if this fails. */
    fun write(state: String) {
        try {
            val out = file.startWrite()
            try {
                out.write(state.encodeToByteArray())
                file.finishWrite(out)
            } catch (err: IOException) {
                file.failWrite(out)
                throw err
            }
        } catch (err: IOException) {
            Log.e("nudgeling", "cannot write the state", err)
        }
    }

    /** Nobody could read it: kept for a later version instead of being overwritten. */
    fun putAside() {
        val aside = File(path.path + ".unreadable")
        if (!path.renameTo(aside)) Log.e("nudgeling", "cannot put the unreadable state aside")
    }
}
