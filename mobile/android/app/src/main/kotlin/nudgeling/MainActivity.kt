package nudgeling

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

class MainActivity : ComponentActivity() {
    private lateinit var drawing: Drawing

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        drawing = Drawing(applicationContext)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) { Room(drawing, ::fillScreen) }
        }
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

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Room(drawing: Drawing, fillScreen: (Boolean) -> Unit) {
    var isPod by rememberSaveable { mutableStateOf(false) }
    var flipsX by rememberSaveable { mutableStateOf(false) }
    var flipsY by rememberSaveable { mutableStateOf(true) }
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
        Column(Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(12.dp)) {
            FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = { drawing.play("wave") }) { Text(stringResource(R.string.wave)) }
                Button(onClick = { drawing.play("dance") }) { Text(stringResource(R.string.dance)) }
                Button(onClick = { drawing.play("heart") }) { Text(stringResource(R.string.heart)) }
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
    }
}
