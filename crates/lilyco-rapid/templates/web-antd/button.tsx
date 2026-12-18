import { Button as AntButton } from "antd";
import type { ComponentProps } from "react";

type Props = Omit<ComponentProps<typeof AntButton>, "variant" | "type" | "size"> & {
  type?: "button" | "submit" | "reset";
  variant?: "default" | "secondary" | "ghost" | "destructive";
  size?: "icon" | "sm";
};

export function Button({ type, variant, size, ...props }: Props) {
  return <AntButton htmlType={type ?? "submit"} danger={variant === "destructive"}
    type={variant === "ghost" ? "text" : variant === "secondary" ? "default" : "primary"}
    shape={size === "icon" ? "circle" : "default"} {...props} />;
}
