package dev.samuelba.temoto.feature.deck

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.Page
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.Way
import kotlinx.coroutines.flow.MutableSharedFlow
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w393dp-h851dp-xhdpi")
class PageLoopTest {

    @get:Rule
    val compose = createComposeRule()

    private val turns = MutableSharedFlow<PageId>(extraBufferCapacity = 1)
    private val shown = mutableListOf<Long>()
    private var state by mutableStateOf(DeckUiState())

    private fun setPages(vararg ids: Long) {
        val pages = ids.map { Page(PageId(it), "Page $it", emptyList()) }
        state = DeckUiState(status = LinkStatus.Connected(Way.USB), layout = layout().copy(pages = pages))
    }

    private fun show(vararg ids: Long, direction: LayoutDirection = LayoutDirection.Ltr) {
        setPages(*ids)
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalLayoutDirection provides direction) {
                DeckScreen(state, { if (it is DeckEvent.PageShown) shown += it.page.value }, {}, {}, {}, turns)
            }
        }
        settle()
    }

    private fun change(vararg ids: Long) {
        compose.runOnUiThread { setPages(*ids) }
        compose.waitForIdle()
        settle()
    }

    private fun settle() = compose.mainClock.advanceTimeBy(2_000)

    private fun next() {
        compose.onRoot().performTouchInput { swipeLeft() }
        settle()
    }

    private fun previous() {
        compose.onRoot().performTouchInput { swipeRight() }
        settle()
    }

    private fun onDots(touch: TouchInjectionScope.() -> Unit) {
        compose.onNodeWithContentDescription("Page", substring = true).performTouchInput(touch)
        settle()
    }

    private fun assertAt(number: Int, count: Int) =
        compose.onNodeWithContentDescription("Page $number of $count").assertExists()

    @Test
    fun `a swipe back from the first page shows the last one`() {
        show(1, 2, 3)
        assertAt(1, 3)
        previous()
        assertAt(3, 3)
        assertEquals(listOf(1L, 3L), shown)
    }

    @Test
    fun `a swipe on from the last page shows the first one`() {
        show(1, 2, 3)
        repeat(4) { next() }
        assertAt(2, 3)
        assertEquals(listOf(1L, 2L, 3L, 1L, 2L), shown)
    }

    @Test
    fun `two pages go round both ways`() {
        show(1, 2)
        repeat(2) { next() }
        repeat(3) { previous() }
        assertEquals(listOf(1L, 2L, 1L, 2L, 1L, 2L), shown)
    }

    @Test
    fun `a single page stays`() {
        show(1)
        next()
        previous()
        assertEquals(listOf(1L), shown)
    }

    @Test
    fun `the page stays when others come and go, also after going round`() {
        show(1, 2, 3)
        repeat(7) { next() }
        assertAt(2, 3)
        change(4, 1, 2, 3)
        assertAt(3, 4)
        change(2, 3)
        assertAt(1, 2)
        assertEquals(2L, shown.last())
    }

    @Test
    fun `a page that is added to a single one can be swiped to`() {
        show(1)
        change(1, 2)
        assertAt(1, 2)
        previous()
        assertAt(2, 2)
    }

    @Test
    fun `a screen reader hears of the real pages only`() {
        show(1, 2, 3)
        val pager = compose.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.CollectionInfo))
        val info = pager.fetchSemanticsNode().config[SemanticsProperties.CollectionInfo]
        assertEquals(1 to 3, info.rowCount to info.columnCount)
    }

    @Test
    fun `the computer turns to a page after going round`() {
        show(1, 2, 3)
        previous()
        turns.tryEmit(PageId(2))
        settle()
        assertAt(2, 3)
        assertEquals(2L, shown.last())
    }

    @Test
    fun `a swipe along the dots turns one page`() {
        show(1, 2, 3)
        onDots { swipeLeft() }
        assertAt(2, 3)
        repeat(2) { onDots { swipeRight() } }
        assertAt(3, 3)
        assertEquals(listOf(1L, 2L, 1L, 3L), shown)
    }

    @Test
    @Config(qualifiers = "w851dp-h393dp-land-xhdpi")
    fun `a swipe along the dots at the side turns one page`() {
        show(1, 2, 3)
        onDots { swipeUp() }
        assertAt(2, 3)
        repeat(2) { onDots { swipeDown() } }
        assertAt(3, 3)
        assertEquals(listOf(1L, 2L, 1L, 3L), shown)
    }

    @Test
    fun `a tap beside the dots turns to that side`() {
        show(1, 2, 3)
        onDots { click(Offset(width * 0.9f, centerY)) }
        assertAt(2, 3)
        repeat(2) { onDots { click(Offset(width * 0.1f, centerY)) } }
        assertAt(3, 3)
    }

    @Test
    fun `the dots go the other way where people write from right to left`() {
        show(1, 2, 3, direction = LayoutDirection.Rtl)
        onDots { swipeRight() }
        assertAt(2, 3)
        onDots { click(Offset(width * 0.1f, centerY)) }
        assertAt(3, 3)
    }

    @Test
    fun `the dots of a single page do nothing`() {
        show(1)
        compose.onNodeWithContentDescription("Page", substring = true).assertDoesNotExist()
        compose.onRoot().performTouchInput { click(Offset(width * 0.7f, height - 20.dp.toPx())) }
        settle()
        assertEquals(listOf(1L), shown)
    }
}
