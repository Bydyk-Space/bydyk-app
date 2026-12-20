// The icons a space can have. The names are the backend's; which drawing
// each one gets is decided here.

import type { Component } from "svelte";
import BabyIcon from "@lucide/svelte/icons/baby";
import BookOpenIcon from "@lucide/svelte/icons/book-open";
import BriefcaseIcon from "@lucide/svelte/icons/briefcase";
import CalendarIcon from "@lucide/svelte/icons/calendar";
import CameraIcon from "@lucide/svelte/icons/camera";
import CarIcon from "@lucide/svelte/icons/car";
import CodeIcon from "@lucide/svelte/icons/code";
import CoffeeIcon from "@lucide/svelte/icons/coffee";
import DumbbellIcon from "@lucide/svelte/icons/dumbbell";
import FlagIcon from "@lucide/svelte/icons/flag";
import FolderIcon from "@lucide/svelte/icons/folder";
import GamepadIcon from "@lucide/svelte/icons/gamepad-2";
import GiftIcon from "@lucide/svelte/icons/gift";
import GlobeIcon from "@lucide/svelte/icons/globe";
import GraduationCapIcon from "@lucide/svelte/icons/graduation-cap";
import HeartIcon from "@lucide/svelte/icons/heart";
import HouseIcon from "@lucide/svelte/icons/house";
import InboxIcon from "@lucide/svelte/icons/inbox";
import LeafIcon from "@lucide/svelte/icons/leaf";
import LightbulbIcon from "@lucide/svelte/icons/lightbulb";
import MicIcon from "@lucide/svelte/icons/mic";
import PaletteIcon from "@lucide/svelte/icons/palette";
import PawPrintIcon from "@lucide/svelte/icons/paw-print";
import PlaneIcon from "@lucide/svelte/icons/plane";
import ShoppingCartIcon from "@lucide/svelte/icons/shopping-cart";
import StarIcon from "@lucide/svelte/icons/star";
import UserIcon from "@lucide/svelte/icons/user";
import UsersIcon from "@lucide/svelte/icons/users";
import WalletIcon from "@lucide/svelte/icons/wallet";
import WrenchIcon from "@lucide/svelte/icons/wrench";
import type { Icon } from "./bindings.ts";

/** Every icon, in the order they are offered. */
export const spaceIcons: { value: Icon; label: string; glyph: Component }[] = [
  { value: "inbox", label: "Inbox", glyph: InboxIcon },
  { value: "folder", label: "Folder", glyph: FolderIcon },
  { value: "briefcase", label: "Briefcase", glyph: BriefcaseIcon },
  { value: "house", label: "House", glyph: HouseIcon },
  { value: "user", label: "Person", glyph: UserIcon },
  { value: "users", label: "People", glyph: UsersIcon },
  { value: "heart", label: "Heart", glyph: HeartIcon },
  { value: "star", label: "Star", glyph: StarIcon },
  { value: "book", label: "Book", glyph: BookOpenIcon },
  { value: "school", label: "Graduation cap", glyph: GraduationCapIcon },
  { value: "mic", label: "Microphone", glyph: MicIcon },
  { value: "plane", label: "Plane", glyph: PlaneIcon },
  { value: "cart", label: "Shopping cart", glyph: ShoppingCartIcon },
  { value: "dumbbell", label: "Dumbbell", glyph: DumbbellIcon },
  { value: "gift", label: "Gift", glyph: GiftIcon },
  { value: "camera", label: "Camera", glyph: CameraIcon },
  { value: "code", label: "Code", glyph: CodeIcon },
  { value: "wallet", label: "Wallet", glyph: WalletIcon },
  { value: "calendar", label: "Calendar", glyph: CalendarIcon },
  { value: "coffee", label: "Coffee", glyph: CoffeeIcon },
  { value: "leaf", label: "Leaf", glyph: LeafIcon },
  { value: "palette", label: "Palette", glyph: PaletteIcon },
  { value: "wrench", label: "Wrench", glyph: WrenchIcon },
  { value: "globe", label: "Globe", glyph: GlobeIcon },
  { value: "gamepad", label: "Gamepad", glyph: GamepadIcon },
  { value: "baby", label: "Baby", glyph: BabyIcon },
  { value: "paw", label: "Paw", glyph: PawPrintIcon },
  { value: "car", label: "Car", glyph: CarIcon },
  { value: "lightbulb", label: "Lightbulb", glyph: LightbulbIcon },
  { value: "flag", label: "Flag", glyph: FlagIcon },
];

/** The drawing for one of the icons. */
export function glyphOf(icon: Icon): Component {
  return spaceIcons.find((option) => option.value === icon)?.glyph ?? FolderIcon;
}
