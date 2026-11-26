import type { StoreKind } from "../types/ipc";

interface StoreIconProps {
  store: StoreKind;
  size?: number;
  className?: string;
}

/** Crisp inline vector SVG store emblem (zero external network requests). */
export function StoreIcon({ store, size = 14, className = "" }: StoreIconProps) {
  const common = {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    xmlns: "http://www.w3.org/2000/svg",
    "aria-hidden": true as const,
    className: `shrink-0 ${className}`.trim(),
    "data-store-icon": store,
  };

  switch (store) {
    case "steam":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="9.5" stroke="currentColor" strokeWidth="1.8" />
          <circle cx="15" cy="9.5" r="2.6" stroke="currentColor" strokeWidth="1.8" />
          <circle cx="8.5" cy="14.8" r="2.1" fill="currentColor" />
          <path
            d="M3 12.2L8.4 14.7M10.2 13.7L13.1 11.2"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
          />
        </svg>
      );

    case "gog":
      return (
        <svg {...common}>
          <rect x="3" y="3" width="18" height="18" rx="4" stroke="currentColor" strokeWidth="1.8" />
          <path
            d="M11 8H7.5V12.2H11V10.4H9.4M16.5 8H13.3V12.2H16.5V8ZM11 13.8H7.5V16.8H11V15.3H9.4M13.5 16.5L16.5 13.8"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );

    case "epic":
      return (
        <svg {...common}>
          <path
            d="M5 3.5H19V15.2L12 20.8L5 15.2V3.5Z"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinejoin="round"
          />
          <path
            d="M9 8H15M9 11.5H14M9 15H15M9 8V15"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
          />
        </svg>
      );

    case "amazon":
      return (
        <svg {...common}>
          <path
            d="M8.5 7.2C8.5 5.6 10.1 4.8 12.1 4.8C14.1 4.8 15.3 5.7 15.3 7.6V13.2M15.3 9.2C11 9.2 8.2 9.9 8.2 12C8.2 13.4 9.5 14.3 11.4 14.3C13.2 14.3 14.6 13.4 15.3 12.1"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
          <path
            d="M4.8 16.5C8.9 19.6 14.8 19.8 19.2 16.7M16.9 16.1L19.6 16.5L18.7 19.1"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );

    case "ea":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="9.5" stroke="currentColor" strokeWidth="1.8" />
          <path
            d="M6.8 9.2H11M6.3 12H10.2M5.8 14.8H10.2M12.2 14.8L15.2 9.2L17.8 14.8M13.3 13.2H16.8"
            stroke="currentColor"
            strokeWidth="1.65"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );

    case "ubisoft":
      return (
        <svg {...common}>
          <path
            d="M12 20.5C7.3 20.5 3.5 16.7 3.5 12C3.5 7.3 7.3 3.5 12 3.5C16.7 3.5 20.5 7.3 20.5 12C20.5 15.4 17.8 18 14.5 18C11.4 18 9 15.6 9 12.5C9 9.9 11 8 13.4 8C15.2 8 16.6 9.3 16.6 11C16.6 12.6 15.3 13.8 13.8 13.8C12.7 13.8 12 13 12 12"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
        </svg>
      );

    case "xbox":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="9.5" stroke="currentColor" strokeWidth="1.8" />
          <path
            d="M6.5 6.8C9.8 9.4 14.2 13.6 17.5 17.8M17.5 6.8C14.2 9.4 9.8 13.6 6.5 17.8"
            stroke="currentColor"
            strokeWidth="1.9"
            strokeLinecap="round"
          />
        </svg>
      );

    case "playstation":
      return (
        <svg {...common}>
          <path
            d="M10.5 4.2V19.6M10.5 4.5L15.6 6.2C17.4 6.8 18 8.3 17.6 10.1C17.2 11.7 15.8 12.4 14 11.8L10.5 10.6"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <path
            d="M4.2 16.5L8.2 15.1M13.5 17.2L19.6 15C20.5 14.7 20.5 13.7 19.3 13.4L14.5 14.9"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );

    case "manual":
    default:
      return (
        <svg {...common}>
          <path
            d="M3.5 6.5C3.5 5.4 4.4 4.5 5.5 4.5H9.8L11.6 6.8H18.5C19.6 6.8 20.5 7.7 20.5 8.8V17.5C20.5 18.6 19.6 19.5 18.5 19.5H5.5C4.4 19.5 3.5 18.6 3.5 17.5V6.5Z"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinejoin="round"
          />
          <circle cx="12" cy="13" r="1.7" fill="currentColor" />
        </svg>
      );
  }
}
