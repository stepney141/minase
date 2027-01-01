import net from "../standard-net.json" with { type: "json" };

export const netSourceUrl = `https://huggingface.co/${net.hf_repo}/resolve/${net.hf_revision}/${net.hf_path}`;
export default net;
