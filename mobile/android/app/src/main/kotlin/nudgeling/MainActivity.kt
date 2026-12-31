package nudgeling

import android.Manifest
import android.graphics.Color as AndroidColor
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

class MainActivity : ComponentActivity() {
    private lateinit var drawing: Drawing

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // The room is dark, whatever the phone is set to.
        val bars = SystemBarStyle.dark(AndroidColor.TRANSPARENT)
        enableEdgeToEdge(bars, bars)
        drawing = Drawing(applicationContext)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) { Room(drawing, ::fillScreen) }
        }
    }

    override fun onStop() {
        drawing.save()
        super.onStop()
    }

    override fun onDestroy() {
        drawing.close()
        super.onDestroy()
    }

    /** In the pod nothing but the figure may shine, and it has to stay on. */
    private fun fillScreen(isPod: Boolean) {
        val controller = window.insetsController ?: return
        if (isPod) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            controller.hide(android.view.WindowInsets.Type.systemBars())
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            controller.show(android.view.WindowInsets.Type.systemBars())
        }
        window.attributes = window.attributes.apply {
            screenBrightness = if (isPod) 1f else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
        }
    }
}

private enum class Open { Nothing, Chat, Computer, Options }

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Room(drawing: Drawing, fillScreen: (Boolean) -> Unit) {
    var isPod by rememberSaveable { mutableStateOf(false) }
    var flipsX by rememberSaveable { mutableStateOf(false) }
    var flipsY by rememberSaveable { mutableStateOf(true) }
    // What is open above the buttons.
    var open by rememberSaveable { mutableStateOf(Open.Nothing) }
    val opens = { what: Open -> open = if (open == what) Open.Nothing else what }
    var isMeasuring by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(isPod, flipsX, flipsY, drawing.isReady) {
        drawing.showPod(isPod, flipsX, flipsY)
        fillScreen(isPod)
    }
    BackHandler(enabled = isPod) { isPod = false }

    Box(Modifier.fillMaxSize()) {
        AndroidView(factory = { drawing.view() }, modifier = Modifier.fillMaxSize())
        if (isPod) return@Box
        val problem = drawing.problem
        if (problem != null || !drawing.isReady) {
            val text = problem?.let { stringResource(R.string.failed, it) } ?: stringResource(R.string.loading)
            Text(text, Modifier.align(Alignment.Center).padding(32.dp), color = Color.White)
        }
        if (isMeasuring) {
            Text(
                drawing.report,
                Modifier.align(Alignment.TopStart).safeDrawingPadding().padding(16.dp),
                color = Color.White,
                fontFamily = FontFamily.Monospace,
                style = MaterialTheme.typography.bodySmall,
            )
        }
        val home = drawing.news?.home
        if (drawing.news?.isAway == true && home != null && open == Open.Nothing) {
            Column(
                Modifier.align(Alignment.Center).padding(32.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                val where = if (home.place == "elsewhere") R.string.is_elsewhere else R.string.is_home
                Text(stringResource(where, home.computer), color = Color.White)
                Come(home, drawing::home)
            }
        }
        drawing.news?.let { news ->
            if (!isMeasuring) State(news, Modifier.align(Alignment.TopCenter).safeDrawingPadding().padding(16.dp))
            // The bubble is part of the picture; TalkBack reads this instead.
            Box(
                Modifier.size(1.dp).semantics {
                    liveRegion = LiveRegionMode.Polite
                    contentDescription = news.line
                },
            )
        }
        Column(
            Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(12.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            drawing.news?.home?.let { home ->
                if (open == Open.Chat) Chat(home, drawing::home)
                if (open == Open.Computer) Computer(home, drawing::home)
            }
            if (open == Open.Options) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { isPod = true }) { Text(stringResource(R.string.pod)) }
                    FilterChip(flipsX, { flipsX = !flipsX }, { Text(stringResource(R.string.flip_x)) })
                    FilterChip(flipsY, { flipsY = !flipsY }, { Text(stringResource(R.string.flip_y)) })
                    FilterChip(isMeasuring, { isMeasuring = !isMeasuring }, { Text(stringResource(R.string.measure)) })
                }
                Text(
                    stringResource(R.string.pod_hint),
                    color = Color.White,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            val isAsleep = drawing.news?.isAsleep == true
            val isHere = drawing.news?.isAway == false
            // With the keyboard there is only room for what is written.
            val isWriting = WindowInsets.isImeVisible
            if (!isWriting) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Care("🍎", R.string.apple, isHere && !isAsleep) { drawing.act("apple") }
                Care("🍰", R.string.cake, isHere && !isAsleep) { drawing.act("cake") }
                Care("🍙", R.string.onigiri, isHere && !isAsleep) { drawing.act("onigiri") }
                Care("🍵", R.string.tea, isHere && !isAsleep) { drawing.act("tea") }
                Care("🎵", R.string.dance, isHere && !isAsleep) { drawing.act("dance") }
                if (isAsleep) {
                    Care("☀️", R.string.wake, isHere) { drawing.act("wake") }
                } else {
                    Care("🌙", R.string.bed, isHere) { drawing.act("bed") }
                }
            }
            if (!isWriting || open == Open.Chat) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Care("💬", R.string.chat) { opens(Open.Chat) }
                drawing.news?.home?.takeIf { it.isPaired }?.let { home ->
                    Talk(home, drawing::home)
                    if (home.speaks) Care("🤫", R.string.hush) { drawing.home("hush") }
                }
                Care("💻", R.string.computer) { opens(Open.Computer) }
                Care("⚙️", R.string.options) { opens(Open.Options) }
            }
        }
    }
}

/** Opens and closes the microphone. */
@Composable
private fun Talk(home: Home, act: (String, String) -> Unit) {
    val context = LocalContext.current
    val open = { act("microphone", if (Sound.cancelsEcho()) "echo" else "on") }
    val asks = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { if (it) open() }
    if (home.isListening) {
        Care("🔴", R.string.stop_listening) { act("microphone", "off") }
    } else {
        Care("🎤", R.string.listen, home.canListen) {
            if (Sound.isAllowed(context)) open() else asks.launch(Manifest.permission.RECORD_AUDIO)
        }
    }
}

@Composable
private fun Care(picture: String, name: Int, isEnabled: Boolean = true, act: () -> Unit) {
    val text = stringResource(name)
    FilledTonalIconButton(act, Modifier.semantics { contentDescription = text }, isEnabled) {
        Text(picture, Modifier.clearAndSetSemantics {}.alpha(if (isEnabled) 1f else 0.4f))
    }
}

/** How it feels, what it lacks and how close you are. */
@Composable
private fun State(news: News, modifier: Modifier) {
    val names = listOf(R.string.rest, R.string.food, R.string.closeness, R.string.play, R.string.curiosity)
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        val days = pluralStringResource(R.plurals.days, news.days, news.days)
        Text("${news.bond} · $days", color = Color.White, style = MaterialTheme.typography.titleSmall)
        LinearProgressIndicator({ news.progress }, Modifier.fillMaxWidth().height(4.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            names.zip(news.needs).forEach { (name, level) ->
                Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}) {
                    Text(
                        stringResource(name),
                        color = Color.White,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.labelSmall,
                    )
                    LinearProgressIndicator({ level }, Modifier.fillMaxWidth().height(4.dp))
                }
            }
        }
        val wish = news.wish?.let { " · " + stringResource(R.string.wishes, it) }.orEmpty()
        Text(news.feeling + wish, color = Color.White, style = MaterialTheme.typography.bodySmall)
    }
}
