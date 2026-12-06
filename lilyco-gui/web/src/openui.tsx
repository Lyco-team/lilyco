import { createContext, useContext } from "react";
import { createLibrary, defineComponent, Renderer } from "@openuidev/react-lang";
import { z } from "zod/v4";
import { Button } from "@/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/ui/card";
import type { Actions } from "./views";

const actionContext = createContext<Actions | null>(null);

const Text = defineComponent({
  name: "Text",
  description: "A text paragraph",
  props: z.object({ text: z.string() }),
  component: ({ props }) => <p className="whitespace-pre-wrap wrap-anywhere">{props.text}</p>,
});

const CommandButton = defineComponent({
  name: "CommandButton",
  description: "Open the form of a visible Lilyco command. The user runs it from the form.",
  props: z.object({ label: z.string(), command: z.string() }),
  component: ({ props }) => {
    const actions = useContext(actionContext);
    return <Button type="button" variant="outline" className="min-h-11 max-w-full whitespace-normal" disabled={!actions?.canSelect(props.command)}
      onClick={() => actions?.select(props.command)}>{props.label}</Button>;
  },
});

const leaf = z.union([Text.ref, CommandButton.ref]);

const ResultCard = defineComponent({
  name: "ResultCard",
  description: "A card headed by a title, containing text and command buttons",
  props: z.object({ title: z.string(), content: z.array(leaf) }),
  component: ({ props, renderNode }) => <Card size="sm" className="min-w-0">
    <CardHeader><CardTitle className="wrap-anywhere">{props.title}</CardTitle></CardHeader>
    <CardContent className="grid min-w-0 gap-2">{renderNode(props.content)}</CardContent>
  </Card>,
});

const Stack = defineComponent({
  name: "Stack",
  description: "A vertical list of result cards, text, or command buttons",
  props: z.object({ items: z.array(z.union([ResultCard.ref, Text.ref, CommandButton.ref])) }),
  component: ({ props, renderNode }) => <div className="grid min-w-0 gap-3">{renderNode(props.items)}</div>,
});

const library = createLibrary({ root: "Stack", components: [Stack, ResultCard, Text, CommandButton] });

export default function GeneratedView({source, streaming, actions}: {source: string; streaming: boolean; actions: Actions}) {
  if (typeof source !== "string" || source.length > 64 * 1024) return null;
  return <actionContext.Provider value={actions}>
    <Renderer library={library} response={source} isStreaming={streaming} />
  </actionContext.Provider>;
}
