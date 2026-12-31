package nudgeling

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.os.Process
import android.util.Log
import kotlin.concurrent.thread

/** What the speech recognition of the computer takes. */
private const val HEARS_RATE = 16_000

/** Quiet for so long, the loudspeaker rests. */
private const val RESTS_AFTER_MS = 1000

/** Loudspeaker and microphone; each has a thread of its own while it is needed. */
internal class Sound(private val context: Context) {
    private val audio = context.getSystemService(AudioManager::class.java)

    @Volatile private var isPlaying = false

    @Volatile private var isRecording = false
    private var player: Thread? = null
    private var recorder: Thread? = null

    /** Music of other apps gets softer while the figure speaks. */
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
        .setAudioAttributes(VOICE)
        .build()

    /** From now on the figure can be heard. */
    fun plays() {
        if (isPlaying) return
        isPlaying = true
        player = thread(name = "voice") { attempt("no loudspeaker", ::play) }
    }

    fun rests() {
        isPlaying = false
        records(false)
        player?.join()
        player = null
    }

    /** Opens or closes the microphone; the user has allowed it before. */
    fun records(on: Boolean) {
        if (on == isRecording) return
        isRecording = on
        recorder?.join()
        recorder = if (on) thread(name = "ears") { attempt("no microphone", ::record) } else null
    }

    private fun attempt(what: String, act: () -> Unit) {
        try {
            act()
        } catch (err: RuntimeException) {
            // It goes on without: the figure can still be read and written to.
            Log.e("nudgeling", what, err)
        }
    }

    private fun play() {
        Process.setThreadPriority(Process.THREAD_PRIORITY_AUDIO)
        val rate = AudioTrack.getNativeOutputSampleRate(AudioManager.STREAM_MUSIC)
        val samples = ShortArray(rate / 100)
        val least = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val track = AudioTrack.Builder()
            .setAudioAttributes(VOICE)
            .setAudioFormat(format(rate, AudioFormat.CHANNEL_OUT_MONO))
            .setBufferSizeInBytes(maxOf(least, samples.size * 2 * 4))
            .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
            .build()
        var written = 0
        var quietMs = RESTS_AFTER_MS
        try {
            while (isPlaying) {
                // The position is a counter of 32 bits that runs over, as this one does.
                val waitingMs = (written - track.playbackHeadPosition).coerceAtLeast(0) * 1000L / rate
                if (Native.play(samples, rate, waitingMs.toInt())) {
                    if (quietMs >= RESTS_AFTER_MS) {
                        audio.requestAudioFocus(focus)
                        track.play()
                    }
                    quietMs = 0
                } else if (quietMs >= RESTS_AFTER_MS) {
                    Thread.sleep(10)
                    continue
                } else {
                    quietMs += 10
                    if (quietMs >= RESTS_AFTER_MS) {
                        track.pause()
                        track.flush()
                        written = 0
                        audio.abandonAudioFocusRequest(focus)
                        continue
                    }
                }
                // Waits until there is room.
                val taken = track.write(samples, 0, samples.size)
                check(taken >= 0) { "the loudspeaker is gone ($taken)" }
                written += taken
            }
        } finally {
            audio.abandonAudioFocusRequest(focus)
            track.release()
        }
    }

    @SuppressLint("MissingPermission") // looked at first
    private fun record() {
        if (!isAllowed(context)) return
        Process.setThreadPriority(Process.THREAD_PRIORITY_AUDIO)
        val samples = ShortArray(HEARS_RATE / 50)
        val least = AudioRecord.getMinBufferSize(HEARS_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val record = AudioRecord.Builder()
            // The source with which the phone does not hear itself.
            .setAudioSource(MediaRecorder.AudioSource.VOICE_COMMUNICATION)
            .setAudioFormat(format(HEARS_RATE, AudioFormat.CHANNEL_IN_MONO))
            .setBufferSizeInBytes(maxOf(least, samples.size * 2 * 4))
            .build()
        val canceler = if (cancelsEcho()) AcousticEchoCanceler.create(record.audioSessionId) else null
        try {
            canceler?.enabled = true
            record.startRecording()
            while (isRecording) {
                val count = record.read(samples, 0, samples.size)
                check(count >= 0) { "the microphone is gone ($count)" }
                Native.hear(samples, count)
            }
            record.stop()
        } finally {
            canceler?.release()
            record.release()
        }
    }

    companion object {
        private val VOICE = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
            .build()

        private fun format(rate: Int, channels: Int) = AudioFormat.Builder()
            .setSampleRate(rate)
            .setChannelMask(channels)
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .build()

        fun isAllowed(context: Context) =
            context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

        /** Without it the user cannot talk over the figure: it would interrupt itself. */
        fun cancelsEcho() = AcousticEchoCanceler.isAvailable()
    }
}
