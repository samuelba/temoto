package dev.samuelba.temoto.feature.deck

import dev.samuelba.temoto.core.model.Page
import dev.samuelba.temoto.core.model.PageId

/**
 * Lets a pager go round: its slots repeat the pages in laps, and it starts in the middle of them.
 */
internal data class PageLoop(val pages: List<Page>) {
    val canTurn get() = pages.size > 1

    fun indexAt(slot: Int): Int = if (pages.isEmpty()) 0 else (slot - START).mod(pages.size)

    fun pageAt(slot: Int): Page? = pages.getOrNull(indexAt(slot))

    /** Stays the same when other pages come and go, so that the pager finds its page again. */
    fun keyAt(slot: Int): Any {
        val page = pageAt(slot) ?: return slot
        return "${(slot - START).floorDiv(pages.size)}/${page.id.value}"
    }

    /** Where the page is in the lap of the slot [from], or null if there is no such page. */
    fun slotOf(page: PageId, from: Int): Int? {
        val index = pages.indexOfFirst { it.id == page }
        return if (index < 0) null else from - indexAt(from) + index
    }

    companion object {
        /** Only has to be more than anyone swipes through. */
        const val SLOTS = 100_000
        const val START = SLOTS / 2
    }
}
