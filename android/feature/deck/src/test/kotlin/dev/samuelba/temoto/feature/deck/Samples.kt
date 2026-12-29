package dev.samuelba.temoto.feature.deck

import dev.samuelba.temoto.core.model.Area
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Face
import dev.samuelba.temoto.core.model.Grid
import dev.samuelba.temoto.core.model.Icon
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.Orientation
import dev.samuelba.temoto.core.model.Page
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.Rgb

internal fun placed(
    id: Long,
    control: Control,
    area: Area = Area(0, 0, 1, 1),
    label: String? = null,
    icon: String? = null,
    background: Int? = null,
) = Placed(
    ComponentId(id),
    area,
    control,
    Face(label, icon?.let { Icon(PictureId(it), isTinted = true) }, background?.let(::Rgb)),
)

internal fun layout(vararg components: Placed, columns: Int = 4, rows: Int = 7, isLight: Boolean = false) = Layout(
    Grid(columns, rows),
    Orientation.PORTRAIT,
    isLight,
    accent = Rgb(0xE4572E),
    pages = listOf(Page(PageId(1), "Home", components.toList()), Page(PageId(2), "More", emptyList())),
    desktop = "ab",
)
