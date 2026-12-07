import Tilt from "react-parallax-tilt";
import { ArrowUpRight, Wifi } from "lucide-react";

export type PassCardTier = "black" | "gold" | "silver" | "white";

interface TierPalette {
  tierMark: string;
  bg: string;
  rim: string;
  shadow: string;
  ink: string;
  subInk: string;
  chip: string;
  monogram: string;
  sheen: string;
  glare: string;
  pill: string;
}

const PALETTES: Record<PassCardTier, TierPalette> = {
  black: {
    tierMark: "BLACK ULTRA",
    bg: "bg-gradient-to-br from-[#141417] via-[#0B0B0D] to-[#1A1815]",
    rim: "border-[#D4AF37]/35 shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]",
    shadow: "shadow-[0_18px_40px_-14px_rgba(0,0,0,0.85)]",
    ink: "text-[#F5F5F7]",
    subInk: "text-[#D4AF37]/80",
    chip: "bg-gradient-to-br from-[#E6C875] via-[#C8A24B] to-[#9E7B2F]",
    monogram: "border-[#D4AF37]/40 text-[#E6C875]",
    sheen: "from-transparent via-[#D4AF37]/14 to-transparent",
    glare: "#E6C875",
    pill: "bg-[#D4AF37]/15 text-[#E6C875] border border-[#D4AF37]/30",
  },
  gold: {
    tierMark: "SATIN GOLD",
    bg: "bg-gradient-to-br from-[#D8BE8B] via-[#C4A364] to-[#AE8B4B]",
    rim: "border-[#F3E5C3]/60 shadow-[inset_0_1px_0_rgba(255,255,255,0.45)]",
    shadow: "shadow-[0_18px_36px_-14px_rgba(174,139,75,0.5)]",
    ink: "text-[#161410]",
    subInk: "text-[#161410]/60",
    chip: "bg-gradient-to-br from-[#F3E5C3] via-[#DFC48A] to-[#B59252]",
    monogram: "border-[#161410]/25 text-[#161410]",
    sheen: "from-transparent via-white/30 to-transparent",
    glare: "#FFF8E7",
    pill: "bg-[#161410]/12 text-[#161410] border border-[#161410]/20",
  },
  silver: {
    tierMark: "TITANIUM SILVER",
    bg: "bg-gradient-to-br from-[#E2E4E9] via-[#CFD3DB] to-[#B9BFC9]",
    rim: "border-white/75 shadow-[inset_0_1px_0_rgba(255,255,255,0.65)]",
    shadow: "shadow-[0_18px_36px_-14px_rgba(100,116,139,0.4)]",
    ink: "text-[#111317]",
    subInk: "text-[#111317]/55",
    chip: "bg-gradient-to-br from-[#F8F9FA] via-[#D8DCE3] to-[#AEB4BF]",
    monogram: "border-[#111317]/20 text-[#111317]",
    sheen: "from-transparent via-white/45 to-transparent",
    glare: "#FFFFFF",
    pill: "bg-[#111317]/10 text-[#111317] border border-[#111317]/15",
  },
  white: {
    tierMark: "CERAMIC WHITE",
    bg: "bg-gradient-to-br from-[#FFFFFF] via-[#F5F6F8] to-[#EAECEF]",
    rim: "border-[#D4D7DD] shadow-[inset_0_1px_0_rgba(255,255,255,0.9)]",
    shadow: "shadow-[0_16px_32px_-14px_rgba(15,23,42,0.16)]",
    ink: "text-[#111113]",
    subInk: "text-[#111113]/50",
    chip: "bg-gradient-to-br from-[#F1F2F4] via-[#E2E4E8] to-[#CDD1D8]",
    monogram: "border-[#111113]/15 text-[#111113]",
    sheen: "from-transparent via-white/70 to-transparent",
    glare: "#FFFFFF",
    pill: "bg-[#111113]/8 text-[#111113] border border-[#111113]/15",
  },
};

export interface MetallicPassCardProps {
  tier: PassCardTier;
  title: string;
  brandMonogram?: string;
  holder: string;
  cardNo: string;
  expiresText: string;
  quotaText?: string;
  actionLabel?: string;
  compact?: boolean;
  onClick?: () => void;
}

/**
 * X-Money inspired 3D tilt metallic membership pass card.
 * Designed to compose seamlessly with Tailwind v4 and shadcn/ui drawers/dialogs.
 */
export function MetallicPassCard({
  tier,
  title,
  brandMonogram = "L42",
  holder,
  cardNo,
  expiresText,
  quotaText,
  actionLabel,
  compact = false,
  onClick,
}: MetallicPassCardProps) {
  const st = PALETTES[tier];

  return (
    <Tilt
      tiltMaxAngleX={8}
      tiltMaxAngleY={8}
      glareEnable
      glareMaxOpacity={0.22}
      glareColor={st.glare}
      glarePosition="all"
      glareBorderRadius="20px"
      scale={onClick ? 1.018 : 1.008}
      transitionSpeed={500}
      className="rounded-[20px]"
    >
      <div
        role={onClick ? "button" : undefined}
        tabIndex={onClick ? 0 : undefined}
        onClick={onClick}
        onKeyDown={(e) => {
          if (onClick && (e.key === "Enter" || e.key === " ")) {
            e.preventDefault();
            onClick();
          }
        }}
        className={`group relative overflow-hidden rounded-[20px] border ${st.bg} ${st.rim} ${st.shadow} ${st.ink} ${
          compact ? "p-4 aspect-[1.586/1]" : "p-5 aspect-[1.586/1]"
        } flex flex-col justify-between select-none ${
          onClick ? "cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" : ""
        }`}
      >
        <div
          aria-hidden="true"
          className={`pointer-events-none absolute inset-y-0 -left-1/2 w-1/2 bg-gradient-to-r ${st.sheen} animate-card-sheen`}
        />

        <div className="relative flex items-start justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <span
              className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-md border text-[10px] font-bold tracking-tight ${st.monogram}`}
            >
              {brandMonogram}
            </span>
            <div className="min-w-0">
              <div className={`text-[10px] font-semibold tracking-[0.18em] ${st.subInk}`}>
                {st.tierMark}
              </div>
              <div className="text-xs sm:text-sm font-bold truncate">{title}</div>
            </div>
          </div>
          <Wifi className={`h-4 w-4 shrink-0 rotate-90 opacity-60 ${st.subInk}`} />
        </div>

        <div className="relative flex items-center justify-between gap-2 my-1">
          <div className={`h-7 w-10 rounded-md ${st.chip} opacity-90 shadow-inner`} />
          {quotaText && (
            <span className={`rounded-full px-2 py-0.5 text-[10px] font-mono font-semibold ${st.pill}`}>
              {quotaText}
            </span>
          )}
        </div>

        <div className="relative space-y-1.5">
          <div className="font-mono text-xs sm:text-sm tracking-[0.14em] opacity-90 truncate">
            {cardNo}
          </div>
          <div className="flex items-end justify-between gap-2 text-[10px]">
            <div className="min-w-0">
              <div className={`uppercase tracking-wider truncate ${st.subInk}`}>
                {holder}
              </div>
              <div className="font-mono text-xs font-semibold mt-0.5">
                {expiresText}
              </div>
            </div>
            {actionLabel && (
              <span className={`inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[10px] font-semibold shrink-0 ${st.pill}`}>
                {actionLabel}
                <ArrowUpRight className="h-3 w-3" />
              </span>
            )}
          </div>
        </div>
      </div>
    </Tilt>
  );
}
