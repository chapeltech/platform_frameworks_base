#pragma once

#include <PointerControllerInterface.h>

namespace android {

// Every explicit request, including an explicit Arrow or Null icon, wins.
constexpr bool useDisplayDefaultMouseIcon(PointerIconStyle requested, bool stylusHover) {
    return requested == PointerIconStyle::TYPE_NOT_SPECIFIED && !stylusHover;
}

} // namespace android
